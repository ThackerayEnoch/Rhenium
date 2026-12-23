## MODIFIED Requirements

### Requirement: Admin user updates enforce hierarchy, revoke affected sessions immediately, and forbid user deletion
`PUT /api/admin/users/{id}` MUST require `user:update`, block non-`sysadmin` edits of `admin`/`sysadmin` and disabling the last active `sysadmin`, accept either strong `reset_password` or mutually exclusive `reset_password_mode: OWNER_DEFAULT` (restricted server config, `must_change_initial_password = true`, zero credential echo), log `operation_log`, invalidate `UserProfile(id)`, and revoke sessions immediately. No user deletion endpoint MUST exist.

#### Scenario: Disabling or resetting password revokes the target user's active session immediately
- **WHEN** an admin disables user U or resets user U's password via `PUT /api/admin/users/{id}`
- **THEN** user U's active session is immediately revoked in `SessionStore` and `RedisKey::UserProfile(U)` is invalidated
- **AND** subsequent requests carrying user U's revoked old cookie fail with HTTP 401 (`ErrorCode::AuthTokenExpired`), while unauthenticated requests without a cookie fail with HTTP 401 (`ErrorCode::AuthUnauthorized`)

#### Scenario: Resetting to server fixed initial password enforces restricted first change without credential disclosure
- **WHEN** an authorized admin submits `reset_password_mode = OWNER_DEFAULT` (with `reset_password` omitted) to `PUT /api/admin/users/{id}`
- **THEN** the API hashes the restricted server-configured initial password, sets `password_initialized = false` and `must_change_initial_password = true`, revokes active sessions, and returns `AdminUserDto` without echoing any credential
- **AND** subsequent login with the initial password issues a restricted first-change session until changed, while unavailable config returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing DB or revoking sessions

#### Scenario: Non-sysadmin cannot modify an admin or sysadmin account
- **WHEN** an `admin` actor attempts to update a `sysadmin` or another `admin` target via `PUT /api/admin/users/{id}`
- **THEN** the API rejects the request with HTTP 403 (`ErrorCode::PermForbidden`) without writing to the database

### Requirement: Batch initialization supports explicit uniform and random modes
Authorized callers MUST be able to select a server-configured fixed value, a custom uniform value, a browser-generated 10-character random alphanumeric value per row, or an explicit per-row manual password (`MANUAL_PER_ROW`). The API MUST independently validate combinations and the effective password policy, and explicit modes MUST exclude credential values from responses.

#### Scenario: Custom uniform initialization passes validation
- **WHEN** an authorized caller submits the custom mode with a valid batch value and no per-row password
- **THEN** the same value initializes each account, each account stores an Argon2id hash, and the API returns no copy of that value

#### Scenario: Fixed initialization uses restricted server configuration
- **WHEN** an authorized caller requests fixed mode without any plaintext value and with a valid deployment configuration
- **THEN** each account uses the configured value, stores only its hash and requires server-enforced first change
- **AND** the browser receives no fixed value or reversible representation in any artifact, request or response

#### Scenario: An operator requests the ten-character random format
- **WHEN** an authorized caller submits random mode with a password for each row and no batch password
- **THEN** the API verifies each value has ten ASCII alphanumerics, at least one letter and digit, excludes 0, O, o, 1, I and l, and satisfies the effective policy
- **AND** the API returns the confirmed account identities without returning any submitted value

#### Scenario: Per-row manual initialization validates every password without returning credentials
- **WHEN** an authorized caller submits `MANUAL_PER_ROW` with no batch `initial_password` and an explicit strong password on every row
- **THEN** each account stores an Argon2id hash of its row password, honors effective `need_change_password`, and returns `generated_password = null`
- **AND** if any row omits a password, supplies a weak or reserved value, or sets batch `initial_password`, the API rejects the entire batch with HTTP 400 `ValidationFailed` without creating accounts or echoing credentials

#### Scenario: A credential mode or format violates a restriction
- **WHEN** a custom value is missing, an incompatible field is supplied, fixed mode opts out of first change, or random or custom input violates a format or policy requirement
- **THEN** the API rejects the batch before creating any account with a safe error and without echoing any credential

#### Scenario: Restricted fixed configuration is unavailable
- **WHEN** fixed mode is requested and its server configuration is absent or fails the effective policy
- **THEN** the request returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing accounts or revealing the configuration
- **AND** other modes remain available
