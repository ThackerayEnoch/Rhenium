# Design

## Context

The production Compose template currently defaults `AUTH_SESSION_COOKIE_SECURE` to `true`. Container Nginx (`deploy/nginx/prod.conf:15–25,56,69`) already computes `$rhenium_forwarded_proto` gated by `$rhenium_from_trusted_proxy` and overwrites `X-Forwarded-Proto` before proxying to `rhenium-api`. Inside `rhenium-api`, `governance_middleware` wraps all mounted authentication middlewares and handlers.

Session lookup currently extracts only a single credential (`extract_token_with_source` via `.find_map`). Required and optional authentication share `SessionStore::authenticate_with_context` and `run_authenticated`, while `POST /api/auth/logout` revokes only the single extracted token.

## Goals / Non-Goals

- Apply one unified `SessionCookieSecure` mode (`Always` / `Never` / `Auto`) and request transport context across login, legacy login, cookie renewal, logout, password change, and first-password change.
- Admit the first active Rhenium session behind stale duplicate `Authorization` cookies while preserving strict Bearer precedence and bounded store load.
- Guarantee logout never reports false full success when a revocation fails or when `> 8` distinct non-empty `Authorization` cookies are present.
- Non-goals: changing Nginx scripts, frontend code, database schema, Redis key layout, or supporting seamless same-host HTTPS-to-HTTP cookie downgrade against `RFC 6265bis §5.7`.

## Decisions

1. **Three-state `SessionCookieSecure` & Request Transport**:
   - Define `SessionCookieSecure { Always, Never, Auto }` in `rhenium-infra` (re-exported by `rhenium-auth`), defaulting to `Never` (`false`). TOML accepts booleans `true`/`false` and ASCII case-insensitive string `"auto"`; `AUTH_SESSION_COOKIE_SECURE` accepts trimmed ASCII case-insensitive `"true"`, `"false"`, or `"auto"` with precedence `env > TOML > default`. Any other type or value fails startup.
   - `governance_middleware` inserts `RequestTransport { is_https: bool }` into request extensions. When `trust_proxy_headers == true`, inspect `X-Forwarded-Proto` header(s) in order and take the first non-empty trimmed token from valid UTF-8 header values (`https` -> `true`, `http` -> `false`, ASCII case-insensitive); absent, non-UTF-8, or unrecognized values fall back to the request URI scheme (`https` -> `true`, else `false`). When `trust_proxy_headers == false`, ignore `X-Forwarded-Proto` and check only the request URI scheme.
   - All cookie builders (`build_session_cookie`, `build_clear_session_cookie`) take `request_is_https: bool` and emit `; Secure` iff `config.cookie_secure.is_secure(request_is_https)` is true.
   - **Deployment precondition**: `trust_proxy_headers=true` in `rhenium-api` does not verify peer IPs itself; production deployments MUST expose `rhenium-api` only behind controlled container Nginx (`deploy/nginx/prod.conf`), which overwrites untrusted external `X-Forwarded-Proto` headers.

2. **Mixed-Access Support Boundary (`RFC 6265bis §5.7` Step 16)**:
   - Supported modes under `auto`: (a) clean HTTP access (browser has no prior `Secure` `Authorization` cookie for that host), (b) trusted HTTPS access, and (c) separate-host HTTP/HTTPS access.
   - Same-host HTTPS-to-HTTP downgrade is **explicitly unsupported**: per `IETF draft-ietf-httpbis-rfc6265bis-22 §5.7` step 16, once a browser holds a `Secure` cookie for `(host, Path=/)`, a plain HTTP `Set-Cookie` cannot overwrite or clear it, and the browser will not transmit that `Secure` cookie over HTTP for the server to revoke. Recommended deployment is a single fixed scheme per host (HTTPS-only or distinct hosts for HTTP vs HTTPS). Recovery path if a user switches a same-host browser from HTTPS to HTTP: access over HTTPS or clear the site's browser cookies.

3. **Multi-Cookie Authentication Selection & Restricted-Session Non-Fallthrough**:
   - If a non-empty `Authorization: Bearer <token>` header is present, select ONLY that Bearer token and never inspect or fall back to `Cookie` headers. (A blank `"Bearer "` header without a token keeps existing fallthrough to `Cookie`.)
   - Otherwise, scan all `Cookie` headers in request order, extract non-empty `Authorization` cookie values, deduplicate while preserving first-seen order, and cap at `MAX_COOKIE_AUTH_CANDIDATES = 8`.
   - Iterate candidates in order via `store.authenticate_with_context`:
     - Only `Ok(None)` (missing/unreadable) or `Err(AuthTokenExpired)` allows advancing to the next candidate.
     - Any other store error (e.g., `ServiceUnavailable`) aborts immediately and returns that error (fail-closed).
     - The **first** candidate returning `Ok(Some(context))` is selected permanently for this request and passed to `run_authenticated`. If that winning session is a restricted first-password session calling a disallowed route, `run_authenticated` rejects with HTTP `403 AUTH_FIRST_PASSWORD_REQUIRED` without renewing TTL and **without** falling through to later cookies (preventing identity switching).
     - On optional routes, if no candidate succeeds, return the first `AuthTokenExpired` store error if any occurred; otherwise proceed with `OptionalUser(None)`.

4. **Unified Bounded Logout Semantics**:
   - If a non-empty `Authorization: Bearer <token>` header is present: revoke ONLY that Bearer token. On success, return `200 OK` with root-path clear `Set-Cookie` (using configured Secure mode); on store error, return the error without emitting a clear `Set-Cookie`.
   - Otherwise (Cookie-only): deduplicate non-empty `Authorization` cookie values across all `Cookie` headers in request order, stopping once `MAX_COOKIE_AUTH_CANDIDATES + 1` (`9`) distinct values are observed:
     - **If `> 8` distinct non-empty values exist**: reject immediately with HTTP `400` (`ErrorCode::BadRequest`, e.g. `"检测到过多重复登录 Cookie，请清理浏览器站点 Cookie 后重试"`), perform zero store mutations, and emit **no** `Set-Cookie` clear header (preventing root-path deletion from shifting a 9th cookie into positions `1..=8`). Client recovery: clear browser site cookies (or authenticate via Bearer) and retry.
     - **If `0` values exist**: return `200 OK` with root-path clear `Set-Cookie`.
     - **If `1..=8` distinct non-empty values exist**: attempt `store.logout(&token)` on **every** token in the selected set in request order (best-effort; do NOT abort on the first failure so subsequent valid sessions in the set are still revoked). Track the first store error if any occurs:
       - If all revocations succeed: return `200 OK` with root-path clear `Set-Cookie` (using configured Secure mode).
       - If any revocation fails: emit **no** `Set-Cookie` clear header and return the first captured store error (e.g. `503 ServiceUnavailable`). Because `store.logout` on an already-revoked token is idempotent, retrying logout safely revokes any remaining tokens.
   - Document the `400` response on `POST /api/auth/logout` in `#[utoipa::path]` (reusing existing `ErrorCode::BadRequest`, no new `ErrorCode` variant) and sync generated contracts (`contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`) via `make sync-contracts` (never hand-editing generated artifacts) and verify via `make verify-contracts`.

## Risks / Trade-offs

- **HTTP transport exposure**: Under `auto`, plain HTTP requests carry session cookies without TLS confidentiality. HTTPS-only operators should explicitly pin `AUTH_SESSION_COOKIE_SECURE=true`.
- **Upgrade & rollback behavior**: Existing `.env.prod.local` files that explicitly set `AUTH_SESSION_COOKIE_SECURE=true` will NOT automatically change to `auto` on upgrade; operators must explicitly edit or remove that override. Rolling back to `AUTH_SESSION_COOKIE_SECURE=true` only affects future cookie issuance, renewal, and clearing and does not retroactively purge existing non-`Secure` cookies already stored in browsers.
- **Same-host HTTPS -> HTTP limitation**: Per `RFC 6265bis §5.7` step 16, same-host downgrade after HTTPS login cannot overwrite or clear an existing `Secure` cookie over HTTP; users must return to HTTPS or clear site cookies.
- **Store lookup bound**: Up to 8 cookie lookups per request bound Redis load; a valid 9th distinct cookie is ineligible for authentication, and `> 8` distinct cookies on logout fail closed with `400 BAD_REQUEST` rather than falsely claiming full revocation.
- **Verification boundaries**: Backend verification uses in-process routers, an in-process RFC 6265bis §5.7 step-16 cookie-jar harness, `scripts/tests/nginx-proxy-entrypoint.sh`, read-only/synced OpenAPI contract checks, and offline Compose rendering across 4 env matrices. Password-change DB handlers depend on PostgreSQL, so their transport-aware clear-cookie wiring is verified through shared builder tests and handler call-site inspection within this task.
