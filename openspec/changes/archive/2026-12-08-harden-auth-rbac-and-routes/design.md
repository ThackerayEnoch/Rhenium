# Design: Harden Auth, RBAC, Four-Tier Routing, and OpenAPI Security Contracts

## Context

Owner decisions finalized for this change:
- **1B-Full Compatibility**: New password writes always use `Argon2id` (PHC `$argon2id$...`); verification accepts `Argon2id`, `{bcrypt}` / bare BCrypt (`$2a$`/`$2b$`/`$2y$`), legacy HustOJ/UJNOJ `{md5}` (`Base64(SHA1_raw(MD5_hex(pw) || salt4) || salt4)`), and bare 32-char hex MD5, returning `VerifyOutcome::VerifiedNeedsRehash` for all legacy or weak-parameter formats.
- **2A Single-Login Session**: Preserve single active session per user via atomic Redis Lua (evicting old token on new login, updating `LoginToken`, `LoginUser`, and `OnlineTokenIndex`), supporting both `Authorization: Bearer <token>` and `Cookie: Authorization=<token>` transport, plus instant `revoke_user_sessions(user_id)`.
- **3A Flat API RBAC**: Flat `module:action[:scope]` permission strings with exact and prefix matching, explicit `sysadmin` super-admin bypass, `require_owner_or_permission` ownership guard, route-layer middleware, and idempotent `permission` / `role_permission` seed rows in `db/seed/001_init_rbac_languages.sql`.
- **4A Formal OpenSpec & Contract Sync**: Manage the security boundary and OpenAPI security scheme updates through this OpenSpec change and `make sync-contracts`.

## Deep Module Architecture

1. **`rhenium-auth/src/password.rs`**:
   - Narrow interface: `hash_password(plain)`, `verify_password(plain, stored) -> AppResult<VerifyOutcome>`, `validate_strong_password(plain)` (preserving at least 8 chars with letter + digit, no silent whitespace mutation bug from legacy `StrUtil.cleanBlank`).
   - All CPU-intensive hashing/verification (`Argon2id`, `BCrypt`) runs inside `tokio::task::spawn_blocking`.
   - Constant-time comparison via `subtle::ConstantTimeEq` for MD5/SHA-1 digest verification.
   - Zero secret/plaintext logging.

2. **`rhenium-auth/src/rbac.rs`**:
   - Role code constants (`sysadmin`, `admin`, `problem_editor`, `teacher`, `collaborator`, `user`) matching `db/seed/001_init_rbac_languages.sql`.
   - Flat permission constants grouped by domain (`user:*`, `role:*`, `perm:*`, `online:*`, `login_log:*`, `whitelist:*`, `notice:*`, `issue:*`, `problem:*`, `tag:*`, `contest:*`, `submission:*`, `judge:*`, `monitor:*`, `system_config:*`), omitting removed Phase-1 modules (`group`, `mail`, `remoteAccount`).
   - `PolicyGuard`: `is_sysadmin`, `has_role`, `has_permission`, `has_permission_prefix`, `require_role`, `require_permission`, `require_permission_prefix`, `require_owner_or_permission` (returning `ErrorCode::PermForbidden` or `ErrorCode::PermResourceOwnershipRequired`).
   - Declarative Axum middlewares: `require_permission_middleware` and `require_permission_prefix_middleware` reading `AuthSession` from request extensions (returning `401 AuthUnauthorized` if missing, `403 PermForbidden` if unauthorized).

3. **`rhenium-auth/src/session.rs` & `login_guard.rs`**:
   - `SessionStore`: accepts `CacheClient` and exposes a clean internal seam (`SessionBackend` or pure helper split) so offline tests exercise token issuance, single-login eviction, refresh, logout, and revocation without live Redis.
   - Atomic Lua script `LUA_ISSUE_SINGLE_SESSION`: reads `GET login_user:{uid}`, if old token exists executes `DEL login_token:{old}` and `ZREM online_tokens {old}`, then `SET login_token:{new} <json> EX <ttl>`, `SET login_user:{uid} <new> EX <ttl>`, `ZADD online_tokens <expires_at> <new>`.
   - Atomic Lua script `LUA_REVOKE_USER_SESSION`: reads `GET login_user:{uid}`, deletes `login_token:{old}`, `login_user:{uid}`, and removes `{old}` from `online_tokens`.
   - `LoginGuard`: encapsulates `LoginFailCount(username)` (threshold/lockout check, increment with TTL, clear on success) and `IpLoginSpeed(ip)` (fixed-window counter with TTL, rejecting with `ErrorCode::RateLimitExceeded`).

4. **`rhenium-auth/src/middleware.rs`**:
   - Extractors: `CurrentUser(pub AuthSession)` (returns `401 AuthUnauthorized` when missing) and `OptionalUser(pub Option<AuthSession>)` (`Infallible`).
   - Middlewares: `require_auth_middleware` (alias-compatible with existing `auth_middleware`) and `optional_auth_middleware` (attaches `AuthSession` when a valid token exists, ignores absent/expired/corrupt tokens without failing anonymous requests).
   - Authenticated `user_id` propagation: middleware attaches an internal `AuthenticatedUserId(UserId)` marker onto `Response::extensions` (or shares via request/response seam) so `rhenium-api/src/http.rs` includes `context.user_id` when recording HTTP 500 `SystemErrorRecord` entries without exposing extra data to clients.

5. **Four-Tier Routing & OpenAPI Security Scheme (`rhenium-api`)**:
   - `public_routes`: `/health`, `/api-docs/openapi.json`, public module routes.
   - `optional_auth_routes`: routes wrapped with `optional_auth_middleware` (ready for catalog/problem/contest public endpoints with per-user state).
   - `authenticated_routes`: `/api/submission/*` wrapped with `require_auth_middleware`.
   - `admin_routes`: `/api/admin/monitor/*` wrapped with `require_auth_middleware` + `require_permission_middleware(perm::MONITOR_VIEW)`.
   - `openapi.rs`: attaches `SecurityAddon` (`utoipa::Modify`) defining `bearer_auth` (HTTP Bearer) and `cookie_auth` (apiKey in cookie `Authorization`), and marks protected operations (`ping_submission`, `ping_monitor`) with `security(("bearer_auth" = []), ("cookie_auth" = []))`.

## Risks & Mitigations

- **New cryptographic crates vs `cargo deny` / `cargo audit`**: Pin actively maintained, permissively licensed (`MIT`/`Apache-2.0`) versions of `argon2`, `bcrypt`, `md-5`, `sha1`, `base64`, `subtle` and gate every batch on `cargo deny check all` and `cargo audit` with zero exemptions.
- **OpenAPI / TS contract drift**: Only regenerate contracts in Batch 3 via `make sync-contracts` and verify clean parity via `./scripts/verify-contracts.sh` (6/6 PASS).
- **Testability without live Redis**: Keep Redis command/Lua payload builders and middleware session-lookup seams testable in-memory so all 401/403/OptionalAuth/Admin/500-user_id paths run in offline `oneshot` tests.
