# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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

### Requirement: Bulk creation protects transient credential material

The system MUST keep plaintext out of server logs, telemetry, caches, operation audit records, and persistent application or browser storage. Plaintext is limited to restricted provisioning configuration, authorized request processing, the legacy one-time response, and transient in-memory client state for authorized browser-generated random credential preview and draft/confirmed Excel export.

#### Scenario: A successful response or failure is inspected
- **WHEN** an import succeeds or returns a validation, conflict, authorization or infrastructure error
- **THEN** approved legacy server-generated values appear only in the successful creation response with `Cache-Control: no-store`, and explicit modes (`OWNER_DEFAULT`, `CUSTOM_UNIFORM`, `RANDOM_ALPHANUMERIC_10`, `MANUAL_PER_ROW`) return account data without echoing any submitted credential
- **AND** error bodies, audit records and operational telemetry contain no password or reversible credential representation
