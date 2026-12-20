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
`POST /api/admin/users/import` MUST require `user:create`, reject duplicate usernames within the batch or already present in `user_account` atomically (HTTP 409 `ErrorCode::UserAlreadyExists`) without modifying existing accounts, accept explicit strong passwords or generate one-time cryptographically random strong passwords returned in the import response, and write a single `operation_log` record in the same transaction.

#### Scenario: Batch import with an existing username aborts atomically
- **WHEN** an admin imports a batch where any username already exists in `user_account` or duplicates another row in the batch
- **THEN** the entire transaction rolls back with HTTP 409 (`ErrorCode::UserAlreadyExists`)
- **AND** no existing user is overwritten and no partial rows are persisted

#### Scenario: Batch import generates one-time strong passwords when omitted
- **WHEN** an admin imports valid new users leaving `password` omitted for a row
- **THEN** the API generates a strong random password meeting `PasswordPolicyConfig`, stores its Argon2id hash with `password_initialized = true` only if `need_change_password == false` (default `false`), and returns the generated password once in the response

### Requirement: Admin user updates enforce hierarchy, revoke affected sessions immediately, and forbid user deletion
`PUT /api/admin/users/{id}` MUST require `user:update`, forbid non-`sysadmin` actors from modifying `admin`/`sysadmin` targets, forbid disabling the last active `sysadmin`, require explicit strong passwords for resets (`password_initialized = false`), write `operation_log`, invalidate `UserProfile(id)`, and immediately revoke active sessions on disable, expiry, or reset. No user deletion endpoint MUST exist.

#### Scenario: Disabling or resetting password revokes the target user's active session immediately
- **WHEN** an admin disables user U or resets user U's password via `PUT /api/admin/users/{id}`
- **THEN** user U's active session is immediately revoked in `SessionStore` and `RedisKey::UserProfile(U)` is invalidated
- **AND** subsequent requests carrying user U's old cookie fail with HTTP 401 (`ErrorCode::AuthUnauthorized`)

#### Scenario: Non-sysadmin cannot modify an admin or sysadmin account
- **WHEN** an `admin` actor attempts to update a `sysadmin` or another `admin` target via `PUT /api/admin/users/{id}`
- **THEN** the API rejects the request with HTTP 403 (`ErrorCode::PermForbidden`) without writing to the database
