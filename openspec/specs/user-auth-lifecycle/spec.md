# user-auth-lifecycle Specification

## Purpose

Define Rhenium's end-user authentication and personal account lifecycle: username/password login with pure HttpOnly cookie delivery, policy-gated self-registration, idempotent logout, and authenticated self-service profile and password flows.

## Requirements

### Requirement: Login authenticates credentials, enforces guards and IP policy, and issues an HttpOnly cookie
`POST /api/auth/login` MUST enforce per-IP rate limiting and per-username failure lockout via `LoginGuard`, verify credentials (supporting transparent Argon2id rehash for verified legacy BCrypt/MD5 hashes), reject disabled or expired accounts, enforce live `user_ip_strategy`, record a `login_log` row on every outcome, and issue a single-login session solely via an `HttpOnly; SameSite=Lax; Path=/` cookie without returning the raw token in JSON.

#### Scenario: Successful login delivers session exclusively via HttpOnly cookie
- **WHEN** an active, non-expired user submits valid credentials from an IP allowed by their active IP login strategy
- **THEN** the response returns HTTP 200 with user summary data (`id`, `username`, `nickname`, `roles`, `perms`, `password_initialized`) and NO raw token field in the JSON body
- **AND** the response includes `Set-Cookie: Authorization=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=<ttl>` (plus `; Secure` when `cookie_secure` is enabled)
- **AND** `LoginGuard` failures for that username are cleared and a successful `login_log` entry is recorded

#### Scenario: Legacy password hash silently upgrades to Argon2id on login
- **WHEN** a user logs in with valid credentials stored as `{bcrypt}`, bare BCrypt, `{md5}`, or bare 32-hex MD5
- **THEN** login succeeds and the stored `user_account.password_hash` is updated to an Argon2id PHC hash

#### Scenario: Disabled, expired, or IP-blocked account is rejected
- **WHEN** a user whose account is disabled, past `expire_at`, or blocked by an active non-expired `user_ip_strategy` attempts to log in
- **THEN** no session or cookie is issued and a failed `login_log` entry is recorded
- **AND** an IP-blocked login returns HTTP 403 with `ErrorCode::AuthIpBlocked` without incrementing the password-failure lockout counter

### Requirement: Self-registration is gated by dynamic auth policy and initializes user records atomically
`POST /api/auth/register` MUST read `system_config('auth.policy')` to enforce `allow_register` and `require_student_no`, validate username (`4..=20` lowercase `[a-z0-9_]`) and password (`PasswordPolicyConfig`), and atomically create `user_account` (`password_initialized = true`), `user_statistics`, and default `user` role assignment in one transaction without auto-issuing a login cookie.

#### Scenario: Registration succeeds when open
- **WHEN** `auth.policy.allow_register` is `true` and a client submits unique valid credentials
- **THEN** the API creates `user_account`, `user_statistics`, and `user_role(user)` atomically and returns HTTP 201 without setting an `Authorization` cookie

#### Scenario: Registration rejected when closed or conflicting
- **WHEN** `auth.policy.allow_register` is `false`
- **THEN** `POST /api/auth/register` returns HTTP 403 with `ErrorCode::PermForbidden`
- **AND** duplicate `username`, `email`, or `student_no` returns HTTP 409 with `ErrorCode::UserAlreadyExists`

### Requirement: Logout and self password changes invalidate active sessions cleanly

Logout MUST revoke the presented session idempotently and clear its cookie. Normal password change MUST verify the old password, enforce policy, revoke sessions, and clear the cookie. First change MUST require an uninitialized account and set it initialized. First change MUST retain an unrestricted session's TTL, or revoke all previous sessions and clear the cookie for a restricted account.

#### Scenario: Self password change revokes session and clears cookie

- **WHEN** an authenticated user submits their valid current password and a valid new strong password to `PUT /api/users/me/password`
- **THEN** `password_hash` is updated to Argon2id, the user's active session is revoked in `SessionStore`, and the response clears the Authorization cookie

#### Scenario: First-time password change rejects already-initialized accounts

- **WHEN** an authenticated user with `password_initialized == true` calls `PUT /api/users/me/password/first`
- **THEN** the API rejects the request with HTTP 400 (`ErrorCode::BadRequest`) without modifying the stored hash

#### Scenario: A restricted account completes first change

- **WHEN** the restricted account submits a policy-compliant new password different from its initial password through `PUT /api/users/me/password/first`
- **THEN** the API atomically replaces the hash, initializes the password and removes the first-change restriction
- **AND** previously issued sessions cannot access authenticated operations, even on other API nodes, and the client must sign in again with the new password

### Requirement: Personal profile endpoints enforce field whitelists and nickname permission

For an unrestricted authenticated user, `GET /api/users/me` MUST return the existing full personal details (`id`, `username`, `nickname`, `email`, `student_no`, `avatar_url`, `profile`, `password_initialized`, `roles`, `perms`, statistics). `PUT /api/users/me` MUST restrict changes to nickname with `user:update:nickname`, email and whitelisted profile fields (school, major, real_name, signature), and invalidate the user's profile cache after commit.

#### Scenario: Changing nickname without permission is denied

- **WHEN** an authenticated user lacking `user:update:nickname` (and not `sysadmin`) attempts to change their nickname via `PUT /api/users/me`
- **THEN** the API rejects the update with HTTP 403 (`ErrorCode::PermForbidden`)

### Requirement: Fixed-initial accounts use restricted sessions until first change

A new account created using the configured fixed mode MUST receive a restricted session after a successful login until its initial password is changed. A restricted session MUST only authorize `PUT /api/users/me/password/first` and retain the ability to log out through `POST /api/auth/logout`. Public operations keep their anonymous access rules. First change MUST NOT be treated as proof of identity.

#### Scenario: A restricted token is presented to a business operation

- **WHEN** a valid restricted Cookie or Bearer session attempts a protected operation or presents itself to an optionally authenticated operation
- **THEN** except for the permitted first-change operation, the API responds with HTTP 403 `AUTH_FIRST_PASSWORD_REQUIRED` and does not expose business data or execute the handler
- **AND** no role or permission can grant further business access to that session

#### Scenario: A restricted login is restored after a page reload

- **WHEN** a user logs in with a valid fixed initial password or reloads the client while the restricted session remains valid
- **THEN** login indicates first change is required, or the existing personal-profile probe reports the restriction, and the interface routes to first change and supports logout

#### Scenario: An existing uninitialized account has no fixed-mode restriction

- **WHEN** an account created by the existing flow has an uninitialized password but was not created with the restricted fixed mode
- **THEN** its existing authenticated access and first-change session behavior remain available

### Requirement: Registration policy is discoverable without signing in

`GET /api/auth/registration-policy` MUST be available without authentication, return only effective `allow_register` and `require_student_no`, and use `Cache-Control: no-store`. The registration POST MUST enforce the same policy.

#### Scenario: Registration requires a student number
- **WHEN** a visitor loads policy with registration open and student number required, then sends the registration POST without a meaningful student number
- **THEN** the policy marks it required and registration returns 400 `ValidationFailed` without creating account, role or statistics rows

#### Scenario: Registration closes
- **WHEN** a visitor queries policy and attempts registration after closure
- **THEN** the policy reports closure and the valid POST returns 403 without creating account, role or statistics rows
- **AND** existing login, logout, first-password change and permitted operator create/import remain available

### Requirement: Self-service profile changes follow the global profile policy

The profile update policy MUST gate `PUT /api/users/me` for nickname, email and profile edits when closed (`false`) for callers holding no privileged role (`collaborator`, `user`, or unknown), while exempting callers holding a committed privileged role (`sysadmin`, `admin`, `problem_editor`, or `teacher`) and preserving `user:update:nickname`, password, and administrative account boundaries.

Existing self-service write and cache-invalidation requirements apply only to admitted writes.

#### Scenario: A profile edit is submitted while closed
- **WHEN** a signed-in `collaborator` or `user` attempts a valid self-profile edit while `allow_profile_update` is `false`
- **THEN** the server returns 403 `FeatureDisabled` without altering user data or profile cache state
- **AND** permitted profile reads, administrative record changes, and password flows remain available

#### Scenario: Privileged and mixed-role accounts edit profiles during closure while nickname permission still applies
- **WHEN** a `sysadmin`, `admin`, `problem_editor`, `teacher`, or mixed-role (`teacher` + `user`) caller submits `PUT /api/users/me` while `allow_profile_update` is `false`, or any user submits after reopening (`true`)
- **THEN** the privileged or reopened edit succeeds for allowed fields (still returning 403 when changing nickname without `user:update:nickname`)
- **AND** profile cache epochs and entries are invalidated consistently after commit
