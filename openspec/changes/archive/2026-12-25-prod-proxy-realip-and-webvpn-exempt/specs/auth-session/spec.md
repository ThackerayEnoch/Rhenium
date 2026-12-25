# Delta Specification: auth-session

## MODIFIED Requirements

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
