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
