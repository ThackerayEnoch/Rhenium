## MODIFIED Requirements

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

## ADDED Requirements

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
`POST /api/auth/login/legacy` MUST live in removable `legacy_hustoj`, gated by `allow_legacy_login`, CSRF/same-origin checks, and IP limits BEFORE disk/MySQL access. It MUST verify `Cookie: PHPSESSID`, non-symlink file freshness (`HUSTOJ_SESSION_MAX_AGE_SECS`), full top-level PHP `php` parsing for unique `UJNOJ_user_id`, authoritative `legacy_hustoj_user_binding` (or optional atomic migration), and login parity.

#### Scenario: Legacy login rejects immediately when policy is disabled or cross-site
- **WHEN** `auth.policy.allow_legacy_login` is `false` or the request carries `Sec-Fetch-Site: cross-site`
- **THEN** the API returns HTTP 403 (`ErrorCode::PermForbidden`) without touching `HUSTOJ_SESSION_DIR` or legacy MySQL

#### Scenario: Legacy login rejects invalid, expired, logged-out, malformed, or ambiguous session files
- **WHEN** `auth.policy.allow_legacy_login` is `true` and the `PHPSESSID` or session file is malformed, points to a symlink, exceeds 64 KiB, is empty or missing/null `UJNOJ_user_id` (logged out), has `mtime` older than `HUSTOJ_SESSION_MAX_AGE_SECS` (expired but uncollected), uses an unsupported serialization format, nests a spoofed key inside a string, or duplicates `UJNOJ_user_id`
- **THEN** the API rejects with HTTP 401 (`ErrorCode::AuthInvalidCredentials`) without creating an account or issuing a session and records a failed `login_log`

#### Scenario: Legacy login enforces verifiable binding and safe concurrent migration
- **WHEN** `auth.policy.allow_legacy_login` is `true`, a valid fresh session file uniquely identifies `olduser1`, and `LegacyUserSource` returns an active non-defunct legacy user whose `reg_time + 4 years` is in the future
- **THEN** concurrent same-origin legacy logins atomically create exactly one `user_account` (`password_initialized = false`, `must_change_initial_password = false`, `{md5}`-compatible hash), `user_statistics`, default `user` role, and `legacy_hustoj_user_binding`, using `SAVEPOINT` fallback on concurrent duplicate `email` or `student_no` conflicts, and return HTTP 200 with pure `HttpOnly` `Set-Cookie`
- **AND** if an existing or concurrently registered native account already owns that `username` without a `legacy_hustoj_user_binding` row (or if MySQL is unconfigured for an unbound user), the API rejects without binding, altering, or logging into the native account

#### Scenario: Legacy login enforces defunct, expiry, disabled, and IP policy boundaries
- **WHEN** an unmigrated legacy account has `defunct = 'Y'` or `reg_time + 4 years <= now`, or an already-bound account is disabled, past `expire_at`, missing its bound `user_account`, or blocked by an active `user_ip_strategy`
- **THEN** unmigrated `defunct`/expired rows produce zero account, statistics, role, binding, or cache-epoch writes (while still recording a failed `login_log`), orphaned bindings are rejected without rebinding, no session is issued, and HTTP 403 (`AuthAccountLocked` or `AuthIpBlocked`) or 401 (`AuthInvalidCredentials` for orphaned binding) is returned
- **AND** once a `legacy_hustoj_user_binding` exists, PostgreSQL `user_account.is_disabled` and `expire_at` are authoritative without re-querying MySQL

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
