# User Auth Lifecycle Specification

## Purpose

Define Rhenium's end-user authentication and personal account lifecycle: username/password login with pure HttpOnly cookie delivery, policy-gated self-registration, idempotent logout, and authenticated self-service profile and password flows.

## ADDED Requirements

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
`POST /api/auth/logout` MUST idempotently revoke the presented session token (if any) and clear the `Authorization` cookie (`Max-Age=0`). `PUT /api/users/me/password` MUST verify the current password, enforce `PasswordPolicyConfig`, update `password_hash`, revoke the user's active session, and clear the cookie. `PUT /api/users/me/password/first` MUST succeed only when `password_initialized == false`, set `password_initialized = true`, and retain the active session TTL.

#### Scenario: Self password change revokes session and clears cookie
- **WHEN** an authenticated user submits their valid current password and a valid new strong password to `PUT /api/users/me/password`
- **THEN** `password_hash` is updated to Argon2id, the user's active session is revoked in `SessionStore`, and the response clears the `Authorization` cookie

#### Scenario: First-time password change rejects already-initialized accounts
- **WHEN** an authenticated user with `password_initialized == true` calls `PUT /api/users/me/password/first`
- **THEN** the API rejects the request with HTTP 400 (`ErrorCode::BadRequest`) without modifying the stored hash

### Requirement: Personal profile endpoints enforce field whitelists and nickname permission
`GET /api/users/me` MUST return the authenticated user's full personal details (`id`, `username`, `nickname`, `email`, `student_no`, `avatar_url`, `profile`, `password_initialized`, `roles`, `perms`, statistics). `PUT /api/users/me` MUST restrict updates to `nickname` (requiring `user:update:nickname` when changed), `email`, and whitelisted `profile` fields (`school`, `major`, `real_name`, `signature`), and MUST invalidate `RedisKey::UserProfile(user_id)` after commit.

#### Scenario: Changing nickname without permission is denied
- **WHEN** an authenticated user lacking `user:update:nickname` (and not `sysadmin`) attempts to change their `nickname` via `PUT /api/users/me`
- **THEN** the API rejects the update with HTTP 403 (`ErrorCode::PermForbidden`)
