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

### Requirement: Login guard tracks failure lockouts and IP request rate limits
The authentication module MUST provide a login risk guard backed by `rhenium:auth:fail:{username}` and `rhenium:auth:ip_speed:{ip}` that enforces per-username failure thresholds, clears failure counts on successful login, and rejects excessive per-IP login attempts with `RateLimitExceeded`.

#### Scenario: Username reaches failure threshold
- **WHEN** consecutive login failures for a normalized username reach or exceed the configured threshold
- **THEN** the guard reports the account/attempt as locked until TTL expiry or explicit reset

#### Scenario: IP exceeds login rate window
- **WHEN** login attempts from a client IP exceed the configured rate window limit
- **THEN** the guard returns `ErrorCode::RateLimitExceeded`

### Requirement: Authentication extractors support both required and optional sessions
The authentication module MUST provide a `CurrentUser` extractor for authenticated handlers, an `OptionalUser` extractor for anonymous-or-authenticated handlers, and matching `require_auth_middleware` and `optional_auth_middleware` middlewares accepting both `Authorization: Bearer <token>` and `Cookie: Authorization=<token>`.

#### Scenario: Optional auth middleware with missing or invalid token
- **WHEN** a request hits an optional-auth route with no token or an expired token
- **THEN** the request proceeds to the handler with `OptionalUser(None)`

#### Scenario: Optional auth middleware with valid token
- **WHEN** a request hits an optional-auth route with a valid token
- **THEN** the session is renewed if below threshold and the handler receives `OptionalUser(Some(session))`

### Requirement: Session lifecycle timings are driven by validated configuration
The session store MUST read its session TTL (`token_ttl_secs`) and sliding renewal threshold (`renew_threshold_secs`) from validated configuration rather than hardcoded constants, and MUST reject configurations where `token_ttl_secs == 0`, `renew_threshold_secs == 0`, or `renew_threshold_secs >= token_ttl_secs`.

#### Scenario: Issuing and renewing a session with custom TTL and renewal threshold
- **WHEN** `SessionStore` is configured with `token_ttl_secs = 7200` and `renew_threshold_secs = 1200`
- **THEN** newly issued sessions expire 7200 seconds after issuance
- **AND** reading a session with remaining TTL above 1200 seconds does not extend its expiry
- **AND** reading a session with remaining TTL at or below 1200 seconds extends its expiry back to 7200 seconds

#### Scenario: Rejecting invalid session timing configuration
- **WHEN** session configuration has `token_ttl_secs = 0`, `renew_threshold_secs = 0`, or `renew_threshold_secs >= token_ttl_secs`
- **THEN** configuration validation returns an error before the session store is constructed

### Requirement: API wires validated login guard configuration from service configuration
The API process MUST construct its login guard using the validated `auth.login_guard` settings from API configuration rather than relying solely on hardcoded defaults.

#### Scenario: Custom login guard thresholds loaded from configuration
- **WHEN** API configuration specifies custom positive values for `max_fail_attempts`, `fail_window_secs`, `ip_rate_limit`, and `ip_window_secs`
- **THEN** the constructed login guard enforces those configured thresholds and windows
- **AND** zero values for any login guard field fail configuration validation at startup

### Requirement: Sessions carry login audit metadata and support ZSET-backed online listing
`AuthSession` MUST support optional `login_ip` and `login_at` metadata captured at login, and `SessionStore` MUST provide paginated listing of active online sessions sourced exclusively from `RedisKey::OnlineTokenIndex` (pruning expired entries via `ZREMRANGEBYSCORE`, never using `KEYS *`) returning remaining TTL alongside each active session.

#### Scenario: Listing active online sessions excludes expired tokens without KEYS scan
- **WHEN** multiple users hold active sessions with `login_ip` and `login_at` recorded and one session has expired
- **THEN** listing online sessions prunes expired index entries, returns only active sessions with their `login_ip`, `login_at`, and positive remaining TTL, and does not invoke Redis `KEYS`
