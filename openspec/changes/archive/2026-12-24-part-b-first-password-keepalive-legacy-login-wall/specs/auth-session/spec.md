## MODIFIED Requirements

### Requirement: Session lifecycle timings are driven by validated configuration
The session store MUST load `token_ttl_secs` and `renew_threshold_secs` from validated config and reject zero or `renew_threshold_secs >= token_ttl_secs`. Auth middleware MUST verify admission (including restricted first-password rules) BEFORE any TTL renewal write. On admitted Cookie renewals, it MUST re-emit `Set-Cookie: Authorization=<token>` with full `Max-Age` (preserving unrelated cookies), EXCEPT on `401` or existing `Authorization=` `Set-Cookie`; Bearer renewal MUST NOT add `Set-Cookie`.

#### Scenario: Issuing and renewing a session with custom TTL and renewal threshold
- **WHEN** `SessionStore` is configured with `token_ttl_secs = 7200` and `renew_threshold_secs = 1200`
- **THEN** newly issued sessions expire 7200 seconds after issuance
- **AND** reading a session with remaining TTL above 1200 seconds does not extend its expiry and emits no renewal `Set-Cookie`
- **AND** reading a Cookie-authenticated session with remaining TTL at or below 1200 seconds extends Redis expiry back to 7200 seconds and attaches `Set-Cookie: Authorization=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=7200` (with `; Secure` when `cookie_secure` is true) while preserving any unrelated handler `Set-Cookie` headers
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
