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

`GET /api/auth/registration-policy` MUST be available without authentication, return only effective `allow_register`, `require_student_no`, and `allow_legacy_login` (defaulting `allow_legacy_login` to `false` when absent, and returning sanitized `503 ServiceUnavailable` when malformed or unreadable), and use `Cache-Control: no-store`. The registration POST and legacy login POST MUST enforce the same committed policy.

#### Scenario: Registration requires a student number
- **WHEN** a visitor loads policy with registration open and student number required, then sends the registration POST without a meaningful student number
- **THEN** the policy marks `require_student_no` true and `allow_legacy_login` false by default, and registration returns 400 `ValidationFailed` without creating account, role or statistics rows

#### Scenario: Registration closes
- **WHEN** a visitor queries policy and attempts registration after closure
- **THEN** the policy reports `allow_register = false` and the valid POST returns 403 without creating account, role or statistics rows
- **AND** existing login, logout, first-password change and permitted operator create/import remain available

#### Scenario: Legacy login switch defaults closed and is discoverable before login
- **WHEN** an unauthenticated visitor queries `GET /api/auth/registration-policy` on a fresh or pre-0013 database where `allow_legacy_login` was not explicitly enabled
- **THEN** the response returns HTTP 200 with `Cache-Control: no-store` and `allow_legacy_login: false`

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

### Requirement: Authenticated keepalive endpoint returns a random string and drives synchronized sliding renewal
`GET /api/auth/keepalive` MUST require a normal authenticated session (rejecting restricted sessions with HTTP 403 `AUTH_FIRST_PASSWORD_REQUIRED` before renewal), respond with `Cache-Control: no-store`, and return HTTP 200 `ApiResponse<String>` with a fresh 32-hex CSPRNG string. Classic MUST poll it single-flight every 5 minutes (plus visibility catch-up) ONLY while `authenticated`, staying silent on 200 and transient network/`5xx` errors and stopping on logout or unmount.

#### Scenario: Keepalive renews session and browser cookie once TTL reaches threshold
- **WHEN** a logged-in Cookie client polls `GET /api/auth/keepalive` while remaining session TTL is at or below `renew_threshold_secs`
- **THEN** the API returns HTTP 200 with `Cache-Control: no-store`, a fresh random string in `data`, and a refreshed `Set-Cookie: Authorization=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=<ttl>` (plus `; Secure` when enabled)
- **AND** consecutive calls return distinct random strings

#### Scenario: Keepalive rejects unauthenticated, expired, and restricted sessions without renewal
- **WHEN** `GET /api/auth/keepalive` is called without a session or with an expired/revoked session
- **THEN** the API responds with HTTP 401 (`AUTH_UNAUTHORIZED` or `AUTH_TOKEN_EXPIRED`)
- **AND** calling `GET /api/auth/keepalive` with a restricted first-password session responds with HTTP 403 `AUTH_FIRST_PASSWORD_REQUIRED` without extending TTL or emitting `Set-Cookie`

### Requirement: Legacy HUSTOJ login is policy-gated, isolated for removal, and enforces verifiable binding and session validity
`POST /api/auth/login/legacy` MUST live in removable `legacy_hustoj`, gated by `allow_legacy_login`, CSRF/same-origin checks, and IP limits before disk/MySQL access. It MUST verify a fresh `PHPSESSID` file, normalize its unique top-level HUSTOJ identity, and resolve in order by explicit binding, same-name local account, and atomic MySQL migration. Every resolved account MUST pass PostgreSQL account, IP, and session policy.

#### Scenario: Legacy login rejects immediately when policy is disabled or cross-site
- **WHEN** `auth.policy.allow_legacy_login` is `false` or the request carries `Sec-Fetch-Site: cross-site`
- **THEN** the API returns HTTP 403 (`ErrorCode::PermForbidden`) without touching `HUSTOJ_SESSION_DIR` or legacy MySQL

#### Scenario: Legacy login rejects invalid, expired, logged-out, malformed, or ambiguous session files
- **WHEN** `auth.policy.allow_legacy_login` is `true` and the `PHPSESSID` or session file is malformed, points to a symlink, exceeds 64 KiB, is empty or missing/null `UJNOJ_user_id` (logged out), has `mtime` older than `HUSTOJ_SESSION_MAX_AGE_SECS` (expired but uncollected), uses an unsupported serialization format, nests a spoofed key inside a string, or duplicates `UJNOJ_user_id`
- **THEN** the API rejects with HTTP 401 (`ErrorCode::AuthInvalidCredentials`) without creating an account or issuing a session and records a failed `login_log`

#### Scenario: An explicit binding takes precedence and can resolve to a system administrator
- **WHEN** a verified identity has a `legacy_hustoj_user_binding` row pointing to an existing `user_account`
- **THEN** the API resolves to that account, even if it holds a `sysadmin` role binding or a different account owns the normalized username, without querying MySQL

#### Scenario: A dangling explicit binding fails closed
- **WHEN** a verified identity has a binding row whose referenced account is absent
- **THEN** the API returns HTTP 401 (`AuthInvalidCredentials`) without attempting a username match, querying MySQL, rebinding, or issuing a session

#### Scenario: An eligible account with the same normalized username signs in directly
- **WHEN** the identity has no explicit binding and a local account owns the normalized username
- **AND** the account has neither a `sysadmin` role binding nor a binding to a different legacy identity
- **THEN** the API resolves to that account without querying MySQL or changing `legacy_hustoj_user_binding`
- **AND** it rechecks both exclusions in the session transaction after locking `user_account` with `FOR UPDATE`, before issuing a session

#### Scenario: A same-name account with a disqualifying binding is rejected
- **WHEN** a same-name account reached without an explicit binding holds a `sysadmin` role binding, including a disabled role, or is bound to a different legacy identity at resolution or at the transaction recheck
- **THEN** the API returns HTTP 409 (`UserAlreadyExists`) without issuing a session or changing bindings
- **AND** it logs `unbound_sysadmin_username_conflict` or `local_account_bound_to_other_legacy_user` as the reason

#### Scenario: Legacy login enforces verifiable binding and safe concurrent migration
- **WHEN** a verified identity has neither an explicit binding nor a same-name local account, and `LegacyUserSource` returns a matching non-defunct user whose `reg_time + 4 years` is in the future
- **THEN** the API atomically creates one `user_account` (`password_initialized = false`, `must_change_initial_password = false`, `{md5}`-compatible hash), its `user_statistics`, default `user` role and `mysql_on_demand` binding, and increments the `user_create` cache epoch
- **AND** duplicate email or student number conflicts use the existing savepoint fallback
- **AND** a concurrent username or legacy binding key conflict rolls back the attempt and checks the explicit binding again before applying the same-name account rules

#### Scenario: Legacy login enforces defunct, expiry, disabled, and IP policy boundaries
- **WHEN** an identity absent from both local lookups has no MySQL source configured
- **THEN** the API returns HTTP 401 (`AuthInvalidCredentials`) without creating an account or issuing a session
- **WHEN** on-demand MySQL lookup returns `defunct = 'Y'` or `reg_time + 4 years <= now`
- **THEN** the API returns HTTP 403 (`AuthAccountLocked`) with no account, statistics, role, binding, or cache epoch writes
- **WHEN** a resolved local account is disabled, has `expire_at <= now`, or is blocked by `user_ip_strategy`
- **THEN** the API returns HTTP 403 (`AuthAccountLocked` or `AuthIpBlocked`) without issuing a session
- **AND** these rejected attempts record a failed `login_log`

#### Scenario: Successful legacy login uses the shared session rules
- **WHEN** the resolved account passes its PostgreSQL account and IP checks
- **THEN** the API returns HTTP 200 with the session token only in the `HttpOnly` `Set-Cookie`, enforces configured single-login eviction, and records a successful `login_log`

### Requirement: Classic frontend enforces an app-isolated non-anonymous login wall and legacy-style first-password screen
Classic MUST NOT expose anonymous browsing or topbar Login/Register links. Live pages MUST use their app-isolated `ApiClient`. Managed `401` and recognized `AUTH_FIRST_PASSWORD_REQUIRED` `403` responses (incl. keepalive) MUST mark `ApiError.authHandled`, mutating state/routing/toasting ONLY if alive and matching request generation after any `await`. `/change-password` MUST render the legacy 2-field card.

#### Scenario: Concurrent 401 expiry redirects once with at most one toast and ignores stale, async-raced, or cross-app responses
- **WHEN** multiple live page requests (`requests.ts`, `profile.ts`) and `GET /api/auth/keepalive` fail with HTTP `401` and a second `401` resolves after the first has already invalidated the session and bumped `generation`
- **THEN** both responses receive `ApiError.authHandled = true` through `unwrap()`, the app stops keepalive, redirects once to `/login?redirect=<current>`, and shows at most one expiry toast total across global and page `catch` handlers
- **AND** delayed stale `401` responses after re-login, re-login or unmount occurring while `403` `clone().json()` is in flight, or real business requests in a sibling mounted app instance produce zero unwanted session clearing, redirects, or toasts
- **AND** cold-start deep links defer `/api/users/me` 401 handling to `initialize()` and `router.beforeEach`, preserving `?redirect=<deep-link>`

#### Scenario: Uninitialized user completes legacy-style first-password setup
- **WHEN** a newly migrated user (`password_initialized = false`, unrestricted) signs in via legacy or normal login
- **THEN** the frontend routes to `/change-password` rendering only the centered 2-field new/confirm password card (`pi-key`, `pi-check-circle`, strong-password validation, primary `修改密码` button; logout action only for restricted sessions)
- **AND** after submitting a strong password matching policy, the session stays active and navigates to `/` with a success toast
- **AND** if an already-initialized user navigates to `/change-password` or `/app/auth/password`, the frontend redirects to `/users/{id}?tab=security`

#### Scenario: LoginPage hides disabled auth options fail-closed
- **WHEN** `GET /api/auth/registration-policy` reports `allow_register = false` and `allow_legacy_login = false` (or while policy is pending/failed)
- **THEN** `LoginPage` hides both「注册新账户」and「通过旧系统登录」buttons, and visiting `/register` renders a closed-registration state with a back-to-login action and no active submission form
- **AND** when `allow_legacy_login = true`, `LoginPage` renders「通过旧系统登录」and invokes `POST /api/auth/login/legacy`
