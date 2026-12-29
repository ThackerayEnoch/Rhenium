# Auth Session Specification

## Purpose

Define Rhenium's single-login session lifecycle, immediate revocation, per-account and per-IP login risk controls, and required/optional authentication extractors and middleware behavior.

## Requirements

### Requirement: Single-login session issuance atomically evicts previous user sessions
Issuing a new session for a user MUST atomically evict any previous active token recorded under `rhenium:auth:user:{uid}` (removing both its `rhenium:auth:token:{old}` key and its `rhenium:auth:online_tokens` entry) and store the new token, reverse user mapping, and online-token index entry with the configured session TTL.

#### Scenario: Issuing a second session for an already logged-in user
- **WHEN** a user with an active session logs in again
- **THEN** the previous token is invalidated and removed from the online token index
- **AND** only the newly issued token remains valid for that user

### Requirement: Session revocation takes effect immediately
Revoking a session by token (logout) or by `UserId` (ban, kick, or role/permission change) MUST immediately remove the active token key, reverse user mapping, and online token index entry.

#### Scenario: Revoking a user's session after role change or ban
- **WHEN** an administrator revokes sessions for `UserId`
- **THEN** subsequent requests presenting that user's token are rejected as unauthorized/expired

#### Scenario: Logout honors Bearer precedence
- **WHEN** `POST /api/auth/logout` receives a non-empty `Authorization: Bearer <token>` header (even when accompanied by any number of `Authorization` cookies)
- **THEN** it revokes only the Bearer credential
- **AND** on success returns HTTP 200 with a root-path clear `Set-Cookie` using the configured Secure mode
- **AND** on store error returns the store error without emitting a clear `Set-Cookie`

#### Scenario: Cookie-only logout best-effort revokes up to eight distinct tokens and supports idempotent retry
- **WHEN** `POST /api/auth/logout` receives no non-empty Bearer credential and `1..=8` distinct non-empty `Authorization` cookie values (after deduplicating repeated values across all `Cookie` headers in request order)
- **THEN** it attempts `store.logout` for every selected token in request order without stopping on the first failure
- **AND** if all revocations succeed, it returns HTTP 200 and clears the root-path session cookie using the configured Secure mode
- **AND** if any revocation fails (e.g., a mid-list store error), remaining tokens in the set are still attempted, no clear `Set-Cookie` header is emitted, and the first store error is returned so retrying logout idempotently revokes any remaining tokens

#### Scenario: Cookie-only logout rejects more than eight distinct Authorization cookies
- **WHEN** `POST /api/auth/logout` receives no non-empty Bearer credential and more than eight distinct non-empty `Authorization` cookie values across `Cookie` headers
- **THEN** it rejects with HTTP 400 `BAD_REQUEST` instructing the client to clear browser site cookies and retry
- **AND** it performs no session revocations and emits no `Set-Cookie` clear header so unrevoked trailing cookies are not shifted into the eligible window

#### Scenario: Logout with no credentials succeeds and clears the root-path cookie
- **WHEN** `POST /api/auth/logout` receives neither a non-empty Bearer token nor any non-empty `Authorization` cookie
- **THEN** it returns HTTP 200 and emits a root-path clear `Set-Cookie` using the configured Secure mode

### Requirement: Login guard tracks failure lockouts and IP request rate limits
The authentication module MUST provide a login risk guard backed by `rhenium:auth:fail:{username}` and `rhenium:auth:ip_speed:{ip}` that enforces per-username failure thresholds, clears failure counts on successful login, and rejects excessive per-IP login attempts with `RateLimitExceeded`. Requests whose normalized client IP matches `ip_exempt_list` MUST bypass per-IP rate limiting without affecting per-username lockouts, `login_log` IP auditing, or per-user `user_ip_strategy` enforcement.

#### Scenario: Username reaches failure threshold
- **WHEN** consecutive login failures for a normalized username reach or exceed the configured threshold
- **THEN** the guard reports the account/attempt as locked until TTL expiry or explicit reset

#### Scenario: IP exceeds login rate window
- **WHEN** login attempts from a non-exempt client IP exceed the configured rate window limit
- **THEN** the guard returns `ErrorCode::RateLimitExceeded`

#### Scenario: Exempt WebVPN IP bypasses IP rate limit while preserving account lockout, audit IP, and IP strategy
- **WHEN** `LoginGuard` is configured with `ip_exempt_list` containing `172.16.226.97` (or a canonical CIDR containing it) and repeated `POST /api/auth/login` or `POST /api/auth/login/legacy` requests arrive from IPv4 `172.16.226.97` beyond `ip_rate_limit`
- **THEN** `check_ip_rate_limit` returns `Ok(())` without mutating IP rate-limit counters (and also matches IPv4-mapped IPv6 `::ffff:172.16.226.97` via canonicalization in `LoginGuard` without altering handler `login_log` formatting)
- **AND** consecutive password failures via `POST /api/auth/login` lock the normalized account at `max_fail_attempts`, and an already-locked normalized account is also rejected with `ErrorCode::AuthAccountLocked` by `POST /api/auth/login/legacy` without adding password-failure semantics to the legacy endpoint
- **AND** a user whose active `user_ip_strategy` disallows `172.16.226.97` is still rejected with `ErrorCode::AuthIpBlocked` on both endpoints, while `login_log` records `"172.16.226.97"` for succeeded and rejected IPv4 requests
- **AND** login attempts from a non-exempt IP remain throttled after `ip_rate_limit`

#### Scenario: Empty IP is rejected and non-IP sentinel is never treated as exempt
- **WHEN** `check_ip_rate_limit` receives a blank/whitespace IP string or a non-IP sentinel string such as `"unknown"`
- **THEN** a blank/whitespace IP string returns an error
- **AND** a non-IP sentinel string does not match `ip_exempt_list` and remains subject to normal rate-limit counting

### Requirement: Authentication extractors support both required and optional sessions
The authentication module MUST provide a `CurrentUser` extractor for authenticated handlers and an `OptionalUser` extractor for anonymous-or-authenticated handlers, with matching authentication middleware accepting Bearer credentials or `Authorization` cookies. A non-empty `Authorization: Bearer <token>` MUST be used exclusively. Otherwise, the first eight distinct non-empty `Authorization` cookie values are eligible in request order across all `Cookie` headers.

#### Scenario: Optional auth middleware with missing or invalid token
- **WHEN** an optional route receives no credential or the selected credentials have no corresponding session
- **THEN** the request proceeds with `OptionalUser(None)`

#### Scenario: Optional auth middleware with valid token
- **WHEN** an optional route receives a valid credential
- **THEN** the session is renewed if below threshold and the handler receives `OptionalUser(Some(session))`

#### Scenario: A stale cookie precedes a valid cookie
- **WHEN** a required or optional route receives a stale cookie followed by a valid cookie within the 8-candidate limit
- **THEN** authentication uses the first valid session and any renewal reissues only the winning cookie token

#### Scenario: A restricted valid cookie precedes a normal valid cookie
- **WHEN** a request to a route disallowed for restricted first-password sessions carries a valid restricted `Authorization` cookie followed by a valid normal `Authorization` cookie
- **THEN** authentication selects the first valid (restricted) session, rejects with HTTP 403 `AUTH_FIRST_PASSWORD_REQUIRED`, does not renew TTL, and does NOT fall through or switch identity to the second cookie

#### Scenario: An invalid Bearer credential accompanies a valid cookie
- **WHEN** the non-empty Bearer token has no corresponding session and a cookie holds a valid session
- **THEN** a required route responds with HTTP 401 `AUTH_TOKEN_EXPIRED`
- **AND** an optional route proceeds with `OptionalUser(None)`

#### Scenario: No eligible credentials are present
- **WHEN** a request supplies no non-empty Bearer token or eligible cookie
- **THEN** required authentication responds with HTTP 401 `AUTH_UNAUTHORIZED` and optional authentication proceeds anonymously

#### Scenario: No eligible cookie corresponds to a valid session
- **WHEN** a request supplies cookie candidates within the 8-candidate bound (or a valid cookie only appears after the 8th distinct candidate) and none of the first eight distinct candidates resolves to a valid session
- **THEN** required authentication responds with HTTP 401 `AUTH_TOKEN_EXPIRED`
- **AND** optional authentication proceeds anonymously if all checked candidates are missing or returns the first explicit `AUTH_TOKEN_EXPIRED` store error, if any

#### Scenario: A cookie lookup encounters a store failure
- **WHEN** the store returns an error other than `AUTH_TOKEN_EXPIRED` while checking a cookie candidate
- **THEN** both middleware return the error immediately without trying subsequent cookie tokens

### Requirement: Session lifecycle timings are driven by validated configuration
The session store MUST load `token_ttl_secs` and `renew_threshold_secs` from validated config and reject zero or `renew_threshold_secs >= token_ttl_secs`. Auth middleware MUST verify admission (including restricted first-password rules) BEFORE any TTL renewal write. On admitted Cookie renewals, it MUST re-emit `Set-Cookie: Authorization=<token>` with full `Max-Age` (preserving unrelated cookies), EXCEPT on `401` or existing `Authorization=` `Set-Cookie`; Bearer renewal MUST NOT add `Set-Cookie`.

#### Scenario: Issuing and renewing a session with custom TTL and renewal threshold
- **WHEN** `SessionStore` is configured with `token_ttl_secs = 7200` and `renew_threshold_secs = 1200`
- **THEN** newly issued sessions expire 7200 seconds after issuance
- **AND** reading a session with remaining TTL above 1200 seconds does not extend its expiry and emits no renewal `Set-Cookie`
- **AND** reading a Cookie-authenticated session with remaining TTL at or below 1200 seconds extends Redis expiry back to 7200 seconds and attaches `Set-Cookie: Authorization=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=7200` (with `; Secure` according to the configured cookie Secure mode and request transport) while preserving any unrelated handler `Set-Cookie` headers
- **AND** reading a Bearer-authenticated session at or below 1200 seconds extends Redis expiry without adding a middleware `Set-Cookie` (while preserving handler-emitted clear cookies)

#### Scenario: Disallowed restricted-session requests never extend TTL or emit renewal cookies
- **WHEN** a restricted first-password session whose remaining TTL is at or below `renew_threshold_secs` calls a disallowed route such as `GET /api/auth/keepalive`
- **THEN** the middleware rejects with HTTP 403 `AUTH_FIRST_PASSWORD_REQUIRED` before running renewal
- **AND** emits no `Set-Cookie`, and leaves token TTL, user-key TTL, and `OnlineTokenIndex` score (or InMemory expiry) strictly unextended

#### Scenario: Renewal never overwrites handler Authorization clear cookies or 401 responses
- **WHEN** a Cookie-authenticated request at or below `renew_threshold_secs` completes with a handler-emitted `Set-Cookie: Authorization=; Max-Age=0` (such as password change or restricted first-change) OR returns HTTP `401`
- **THEN** the middleware MUST NOT append a renewed `Authorization` cookie, and handler clear cookies remain intact

#### Scenario: Rejecting invalid session timing configuration
- **WHEN** session configuration has `token_ttl_secs = 0`, `renew_threshold_secs = 0`, or `renew_threshold_secs >= token_ttl_secs`
- **THEN** configuration validation returns an error before the session store is constructed

### Requirement: API wires validated login guard configuration from service configuration
The API process MUST construct its login guard using the validated `auth.login_guard` settings from API configuration (including `ip_exempt_list`) rather than relying solely on hardcoded defaults.

#### Scenario: Custom login guard thresholds loaded from configuration
- **WHEN** API configuration specifies custom positive values for `max_fail_attempts`, `fail_window_secs`, `ip_rate_limit`, and `ip_window_secs`
- **THEN** the constructed login guard enforces those configured thresholds and windows
- **AND** zero values for any login guard field fail configuration validation at startup

#### Scenario: Exempt IP list wired from configuration with startup validation
- **WHEN** API configuration specifies valid canonical entries in `auth.login_guard.ip_exempt_list`
- **THEN** the constructed login guard exempts matching client IPs from per-IP rate limiting while preserving account failure lockouts
- **AND** invalid, non-canonical, dotted-quad IPv6, `::ffff:0:0/96`, or `/0` wildcard entries fail configuration validation at startup

### Requirement: Sessions carry login audit metadata and support ZSET-backed online listing
`AuthSession` MUST support optional `login_ip` and `login_at` metadata captured at login, and `SessionStore` MUST provide paginated listing of active online sessions sourced exclusively from `RedisKey::OnlineTokenIndex` (pruning expired entries via `ZREMRANGEBYSCORE`, never using `KEYS *`) returning remaining TTL alongside each active session.

#### Scenario: Listing active online sessions excludes expired tokens without KEYS scan
- **WHEN** multiple users hold active sessions with `login_ip` and `login_at` recorded and one session has expired
- **THEN** listing online sessions prunes expired index entries, returns only active sessions with their `login_ip`, `login_at`, and positive remaining TTL, and does not invoke Redis `KEYS`

### Requirement: Legacy HUSTOJ login distinguishes file permission failures from invalid sessions

When opening the selected HUSTOJ session file returns `PermissionDenied`, the API MUST return HTTP 503 `SERVICE_UNAVAILABLE`. Invalid or missing sessions and missing MySQL users MUST still produce HTTP 401 `AUTH_INVALID_CREDENTIALS`. Structured warnings for cookie validation, session-file failures, and account lookup failures MUST use sanitized reason values and omit cookie values, session bytes, passwords, and connection credentials.

#### Scenario: The session file is present but cannot be opened by the API

- **WHEN** the legacy session directory is accessible and opening the selected session file fails with `PermissionDenied`
- **THEN** the API returns HTTP 503, records `session_file_permission_denied`, and issues no login session

#### Scenario: The session file is missing

- **WHEN** the session directory is accessible and all cookie validation succeeds but the session file is absent
- **THEN** the API returns HTTP 401, records `session_file_not_found`, and issues no login session
