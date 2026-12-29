# Proposal

## Why

Campus HTTP browsers discard `Secure` session cookies after a successful login when `AUTH_SESSION_COOKIE_SECURE` is forced to `true`. In addition, an obsolete `Authorization` cookie on a narrower path or different scope can precede the active cookie in a request (`RFC 6265 §5.4`) and prevent the API from locating the active session or revoking it on logout.

## What Changes

- Add `auto` to the API's session cookie Secure configuration (`[auth.session].cookie_secure` / `AUTH_SESSION_COOKIE_SECURE`), make `auto` the production Compose default, and apply the configured mode consistently to session issuance, renewal, and clearing.
- Explicitly bound `auto` support to clean HTTP access, trusted HTTPS access, and separate-host mixed access (documenting the `RFC 6265bis §5.7` step 16 browser constraint that prevents plain HTTP responses from overwriting or clearing a pre-existing same-host `Secure` cookie).
- Check up to eight distinct non-empty `Authorization` cookies in request order during authentication and admit the first valid session (without falling through on restricted-session rejection). Preserve strict `Authorization: Bearer` precedence.
- Define an unambiguous, bounded `POST /api/auth/logout` contract: honor Bearer-only precedence; for Cookie-only logout with `1..=8` distinct non-empty `Authorization` values, best-effort revoke every selected token and fail without emitting a clear cookie if any revocation fails; for `> 8` distinct non-empty `Authorization` values, reject with HTTP `400` (`BAD_REQUEST`) without mutating state or emitting a clear cookie, and sync the updated `400` response in generated OpenAPI contracts.
- Scope this change to backend session handling, API configuration, production Compose/env templates, and `POST /api/auth/logout` OpenAPI response documentation. Nginx entrypoint code, frontend behavior, and database schema are out of scope.

## Capabilities

### Modified Capabilities

- `auth-session` covers ordered multi-cookie candidate selection, restricted-session non-fallthrough, winning-token renewal, and bounded best-effort logout semantics.
- `service-configuration` covers `SessionCookieSecure` modes (`false` / `true` / `auto`), trusted proxy transport discovery and deployment preconditions, browser same-host downgrade boundaries, and production Compose defaults.

## Impact

The API, infra, auth, and user Rust crates, the API deployment templates (`.env.prod.example`, `deploy/compose.prod.yml`, `config/api.example.toml`), and generated OpenAPI/TS contracts (`contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`, synced via `make sync-contracts` and checked via `make verify-contracts` for `POST /api/auth/logout` `400` reusing existing `ErrorCode::BadRequest`) change. Existing TOML booleans and explicit environment overrides continue to work; existing `.env.prod.local` overrides setting `true` remain unchanged until operators update them.
