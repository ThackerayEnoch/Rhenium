# user-admin-management Specification

## Purpose

Define Rhenium's administrative user listing, provisioning, atomic batch import, account lifecycle updates, immediate session revocation, operation audit logging, and the permanent prohibition of user deletion.

## Requirements

### Requirement: Administrative user listing and creation enforce permissions and forbid hardcoded default passwords
`GET /api/admin/users` MUST require `user:view:all`, deserialize flat `page`, `page_size`, and `keyword` via `axum::extract::Query` (rejecting unknown parameters), and return paginated administrative user records (roles, disabled/expiry state, last login). `POST /api/admin/users` MUST require `user:create`, validate an explicit strong password (rejecting hardcoded defaults or `"reset"`), and create `user_account`, `user_statistics`, `user_role(user)`, and `operation_log` in one transaction.

#### Scenario: Admin lists users with numeric page and page_size query parameters
- **WHEN** an authorized admin requests `GET /api/admin/users?page=1&page_size=15&keyword=alice`
- **THEN** the API deserializes `page = 1` and `page_size = 15` without query string type errors and returns HTTP 200 with paginated matching users
- **AND** a request carrying an undeclared query parameter is rejected with HTTP 400

#### Scenario: Admin creates a single user with an explicit strong password
- **WHEN** an authorized admin posts valid user details and a strong password to `POST /api/admin/users`
- **THEN** the account is created with `password_initialized = false` (unless explicitly opted out), `user_statistics` and default `user` role are created, and an `operation_log` record is written in the same transaction

### Requirement: Batch user import is atomic and rejects duplicate usernames without silent overwrite

`POST /api/admin/users/import` MUST require `user:create`, accept 1–500 items, pre-check `username`, `email`, and `student_no` conflicts before hashing, run salted Argon2id hashing via a bounded pool (`min(cores, 8)`) holding each permit inside its blocking job until exit, and commit atomically with one audit entry. Duplicates MUST return HTTP 409 `UserAlreadyExists`. Omitted mode retains explicit strong passwords or the legacy generator.

#### Scenario: Batch import with an existing username aborts atomically
- **WHEN** an admin imports a batch where any normalized `username`, non-null `email`, or non-null `student_no` already exists in `user_account` or duplicates another row in the batch
- **THEN** the API rejects the batch with HTTP 409 (`ErrorCode::UserAlreadyExists`) before invoking Argon2id password hashing (zero hash calls executed) and writes no partial rows or audit entry
- **AND** no existing user is overwritten

#### Scenario: Parallel Argon2id hashing bounds active blocking jobs under cancellation and preserves row mapping
- **WHEN** an admin submits a valid multi-row batch (under uniform or per-row modes) or concurrent batches overlap with cancellation, timeout, or single-row error injection
- **THEN** each created user receives a distinct random Argon2id salt and its own verified password hash mapped 1:1 to its submitted row even when jobs finish out of order
- **AND** active blocking Argon2id jobs across concurrent import requests never exceed `min(available_parallelism, 8)`, cancelled or failed batches stop queuing remaining rows without writing to storage, and permits recover only after blocking jobs exit

#### Scenario: Batch import generates one-time strong passwords when omitted
- **WHEN** an admin uses a request that omits the batch mode and leaves a row's password omitted
- **THEN** the API generates a strong random password meeting the existing configured policy, stores the Argon2id hash and returns the generated value once in the response
- **AND** `password_initialized` is true only when the effective `need_change_password` is false, with the row setting taking precedence over the batch setting and both omitted resolving to true for `need_change_password`

#### Scenario: Concurrent batches overlap or a response is lost
- **WHEN** two requests attempt to create the same normalized username or reuse a non-null unique email or student number
- **THEN** uniqueness is enforced at commit and the conflicting batch creates zero accounts and no successful-operation audit entry
- **AND** replay of a committed batch cannot overwrite accounts or retrieve a previous credential result

### Requirement: Admin user updates enforce hierarchy, revoke affected sessions immediately, and forbid user deletion
`PUT /api/admin/users/{id}` MUST require `user:update`, enforce role hierarchy and editor/teacher restrictions against all target bindings, protect the last sysadmin, audit edits, revoke affected sessions, and forbid deletion. `AdminUserDto` MUST include caller-specific `can_update` and full-binding `max_role_rank`. The role order is `sysadmin(5)>admin(4)>problem_editor(3)>teacher(2)>collaborator(1)>user(0)` with unknown rank 0.

#### Scenario: Disabling or resetting password revokes the target user's active session immediately
- **WHEN** an authorized actor disables user U or resets user U's password via `PUT /api/admin/users/{id}`
- **THEN** user U's active session is immediately revoked in `SessionStore` and `RedisKey::UserProfile(U)` is invalidated
- **AND** subsequent requests carrying user U's revoked old cookie fail with HTTP 401 (`ErrorCode::AuthTokenExpired`), while unauthenticated requests without a cookie fail with HTTP 401 (`ErrorCode::AuthUnauthorized`)

#### Scenario: Resetting to server fixed initial password enforces restricted first change without credential disclosure
- **WHEN** an authorized actor submits `reset_password_mode = OWNER_DEFAULT` (with `reset_password` omitted) to `PUT /api/admin/users/{id}`
- **THEN** the API hashes the restricted server-configured initial password, sets `password_initialized = false` and `must_change_initial_password = true`, revokes active sessions, and returns `AdminUserDto` without echoing any credential
- **AND** subsequent login with the initial password issues a restricted first-change session until changed, while unavailable config returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing DB or revoking sessions

#### Scenario: Non-sysadmin cannot modify an admin or sysadmin account
- **WHEN** an `admin` attempts to update a `sysadmin` target, OR a `teacher`/`problem_editor` attempts to update a higher-ranked target (including multi-role `[user, problem_editor]` or a target holding an enabled low role plus a disabled higher-rank role), OR an actor lacking `user:update` attempts to update an equal-or-lower target via `PUT /api/admin/users/{id}`
- **THEN** the API rejects the request with HTTP 403 (`ErrorCode::PermForbidden`) without modifying the database or revoking sessions
- **AND** the list returns `can_update = false` and computes `max_role_rank` from all target bindings, including disabled roles, while its role badges show enabled roles

#### Scenario: Role hierarchy permits editing users of equal or lower maximum rank
- **WHEN** a `teacher` with `user:update` updates a `user`, `collaborator`, unknown-role (`rank=0`), or another `teacher`, OR an `admin` with `user:update` updates another `admin` or lower-ranked user via `PUT /api/admin/users/{id}`
- **THEN** the update succeeds under normal validation, operation auditing, profile cache invalidation, and session revocation rules

#### Scenario: Pure problem editors and teachers cannot edit each other's accounts
- **WHEN** an actor different from the target has rank below 4 and holds `problem_editor` without `teacher` or `teacher` without `problem_editor`, and the target has the opposing role among all bindings, including disabled roles
- **THEN** the API rejects the update with `PermForbidden`
- **AND** eligible same-rank edits, actors holding both roles, and edits by `admin` or `sysadmin` remain subject to the base hierarchy, permission check, and existing validation
- **AND** the restrictions permit editing one's own basic information subject to the existing account safeguards

#### Scenario: Identical enabled badges can have different account edit permissions
- **WHEN** a pure problem editor lists a single-role editor and another editor also bound to a disabled teacher role
- **THEN** both rows have only the editor badge and `max_role_rank = 3`, but only the single-role editor has `can_update = true` and can be updated
- **AND** when the teacher role is enabled and the caller holds both roles, the base hierarchy permits editing both targets, while a reader without `user:update` receives `can_update = false` for both

#### Scenario: Administrative mutation responses carry the same edit eligibility
- **WHEN** an operator gets an `AdminUserDto` from the list, single creation, batch import, or account update
- **THEN** `can_update` reflects the caller's permission and role policy for that target, and PUT rechecks authorization in the write transaction

#### Scenario: Payload and public account boundaries remain enforced
- **WHEN** the caller submits both password reset fields or reads the public account profile
- **THEN** the update rejects the conflicting input and the public profile preserves its existing fields and permissions

### Requirement: Batch initialization supports explicit uniform and random modes
Authorized callers MUST be able to select a server-configured fixed value, custom uniform value, browser-generated 10-character random value per row, or per-row manual password (`MANUAL_PER_ROW`). Non-manual modes and `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` MUST satisfy the strong password policy; `MANUAL_PER_ROW` MUST satisfy technical guardrails only. Explicit modes MUST exclude credentials from responses.

#### Scenario: Custom uniform initialization passes validation
- **WHEN** an authorized caller submits the custom mode with a valid batch value and no per-row password
- **THEN** the same value initializes each account, each account stores an Argon2id hash, and the API returns no copy of that value

#### Scenario: Fixed initialization uses restricted server configuration
- **WHEN** an authorized caller requests fixed mode without any plaintext value and with a deployment value that passes policy, including a compliant alphanumeric value
- **THEN** each account uses the configured value, stores only its hash and requires server-enforced first change
- **AND** the API accepts a compliant value without a trailing period. The default policy requires 8–64 printable ASCII characters without whitespace, including at least one ASCII letter and one ASCII digit, with the case-insensitive reserved value `reset` excluded.
- **AND** the import request and response contain no fixed value or reversible representation

#### Scenario: An operator requests the ten-character random format
- **WHEN** an authorized caller submits random mode with a password for each row and no batch password
- **THEN** the API verifies each value has ten ASCII alphanumerics, at least one letter and digit, excludes 0, O, o, 1, I and l, and satisfies the effective policy
- **AND** the API returns the confirmed account identities without returning any submitted value

#### Scenario: Per-row manual initialization validates every password without returning credentials
- **WHEN** an authorized caller submits `MANUAL_PER_ROW` with no batch `initial_password` and a per-row password that is non-empty after trimming whitespace, at most 128 Unicode characters, contains no control characters, and is not the case-insensitive trimmed reserved value `reset` (including short, numeric-only, letter-only, space-containing, or non-ASCII values that do not satisfy the strong password policy)
- **THEN** each account stores an Argon2id hash of the exact submitted row password, honors effective `need_change_password` without forcing server-restricted first-change mode, allows subsequent login with that password, and returns `generated_password = null`
- **AND** if `need_change_password` is enabled for a created account, its first-login password change still enforces the configured strong password policy
- **AND** if any row omits a password, supplies a blank/whitespace-only password, contains any control character, exceeds 128 Unicode characters, matches case-insensitive trimmed `reset`, or sets batch `initial_password`, the API rejects the entire batch with HTTP 400 `ValidationFailed` and a safe non-empty error message without creating accounts or echoing credentials

#### Scenario: A credential mode or format violates a restriction
- **WHEN** a custom value is missing, an incompatible field is supplied, fixed mode opts out of first change, random or custom input violates a format or strong-policy requirement, or manual per-row input violates its technical guardrails
- **THEN** the API rejects the batch before creating any account with a safe descriptive error message and without echoing any credential

#### Scenario: Restricted fixed configuration is unavailable
- **WHEN** fixed mode is requested and its server configuration is absent or fails the effective policy
- **THEN** the request returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing accounts or revealing the configuration
- **AND** other modes remain available

### Requirement: Bulk creation protects transient credential material

The system MUST keep plaintext out of server logs, telemetry, caches, operation audit records, and persistent application or browser storage. Plaintext is limited to restricted provisioning configuration, authorized request processing, the legacy one-time response, and transient in-memory client state for authorized browser-generated random credential preview and draft/confirmed Excel export.

#### Scenario: A successful response or failure is inspected
- **WHEN** an import succeeds or returns a validation, conflict, authorization or infrastructure error
- **THEN** approved legacy server-generated values appear only in the successful creation response with `Cache-Control: no-store`, and explicit modes (`OWNER_DEFAULT`, `CUSTOM_UNIFORM`, `RANDOM_ALPHANUMERIC_10`, `MANUAL_PER_ROW`) return account data without echoing any submitted credential
- **AND** error bodies, audit records and operational telemetry contain no password or reversible credential representation

### Requirement: Authorized admins can explicitly reveal the configured default password

`GET /api/admin/users/default-password` MUST require an authenticated, unrestricted session and `user:update`. The successful response MUST use `Cache-Control: no-store` and put the configured plaintext in `data.password` using `AdminDefaultPasswordDto`. The API MUST keep the value out of logs, audit records, caches and errors.

#### Scenario: Authorized admin requests a valid configured password
- **WHEN** an authenticated admin with `user:update` and an unrestricted session requests the default password and configuration is valid
- **THEN** the API responds HTTP 200 with `Cache-Control: no-store` and the exact configured value in `data.password`
- **AND** the read does not change any account or disclose the value through logs or audit records

#### Scenario: Reset and fixed-mode import remain credential-free
- **WHEN** an authorized admin sends `PUT /api/admin/users/{id}` or selects `OWNER_DEFAULT` for `POST /api/admin/users/import`
- **THEN** success responses contain no credentials, and the existing one-time response for passwords generated in legacy import mode remains available

#### Scenario: Authorized admin requests an unavailable password
- **WHEN** the configured default password is absent or fails the effective policy
- **THEN** the API responds HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without disclosing configuration

#### Scenario: Caller fails authentication or authorization
- **WHEN** the caller is unauthenticated
- **THEN** the API responds HTTP 401
- **AND** an authenticated caller lacking `user:update` or using a restricted first-password session receives HTTP 403 without disclosure

### Requirement: Authorized operators can preflight batch import identifier conflicts
`POST /api/admin/users/import/check` MUST require an unrestricted `user:create` session, reject unknown fields, accept 1–2,000 items with only whitelisted identifiers (`username`, optional `email`, optional `student_no`), normalize and validate each field identically to import, and return HTTP 200 with `Cache-Control: no-store` containing only sorted, deduplicated existing matches (`existing_usernames`, `existing_emails`, `existing_student_nos`) with zero DB writes or profile disclosure.

#### Scenario: Preflight returns only matching existing normalized identifiers
- **WHEN** an authorized operator with `user:create` posts 1–2,000 candidate items to `POST /api/admin/users/import/check` where some normalized usernames, lowercased emails, or trimmed case-sensitive student numbers already exist in `user_account`
- **THEN** the API responds HTTP 200 with `Cache-Control: no-store` listing only the conflicting normalized values in `existing_usernames`, `existing_emails`, and `existing_student_nos`
- **AND** no database rows or audit entries are written and no unrelated user profile fields are disclosed

#### Scenario: Preflight enforces batch size, identifier whitelist, and authorization boundaries
- **WHEN** a caller submits 0 items, more than 2,000 items, an invalid username/email/student_no format, or any unknown or non-whitelisted field (such as password or profile), or lacks an unrestricted `user:create` session
- **THEN** the API rejects invalid payloads with HTTP 400 `ValidationFailed`, unauthenticated callers with HTTP 401, and unauthorized or restricted-session callers with HTTP 403

#### Scenario: Preflight is advisory and authoritative uniqueness remains enforced at import commit
- **WHEN** a conflicting account is created concurrently after `POST /api/admin/users/import/check` returns zero conflicts and before `POST /api/admin/users/import` commits
- **THEN** `POST /api/admin/users/import` still rejects the conflicting batch atomically with HTTP 409 `UserAlreadyExists` without overwriting existing accounts
