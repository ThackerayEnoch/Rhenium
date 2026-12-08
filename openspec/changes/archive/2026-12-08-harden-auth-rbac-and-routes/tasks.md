# Tasks: harden-auth-rbac-and-routes

## 1. Auth-Batch 1 — Password Hashing (`1B-Full`) & RBAC `PolicyGuard` (`3A`)

- [x] 1.1 Add workspace password/crypto dependencies (`argon2`, `bcrypt`, `md-5`, `sha1`, `base64`, `subtle`) to `backend/Cargo.toml` and `backend/crates/rhenium-auth/Cargo.toml` with zero `cargo deny` / `cargo audit` violations. `backend/deny.toml` uses exact-version duplicate skips for upstream-incompatible versions while keeping all other deny checks enabled.
- [x] 1.2 Implement `backend/crates/rhenium-auth/src/password.rs`: Argon2id PHC default hashing, read-only verification for Argon2id, `{bcrypt}` / bare BCrypt (`$2a$/$2b$/$2y$`), legacy HustOJ `{md5}` (`Base64(SHA1_raw(MD5_hex(pw) || salt4) || salt4)`), and bare 32-char hex MD5 with constant-time comparison, `VerifyOutcome::{Verified, VerifiedNeedsRehash, Invalid}`, strong password validation, `spawn_blocking` offload, and unit tests.
- [x] 1.3 Implement `backend/crates/rhenium-auth/src/rbac.rs`: 6 system role constants, flat API permission constants, `PolicyGuard` (exact/prefix/role/`sysadmin`/ownership checks), declarative Axum RBAC middlewares (`require_permission_middleware`, `require_permission_prefix_middleware`), and unit tests.

## 2. Auth-Batch 2 — Single-Login `SessionStore`, `LoginGuard`, and Extractors/Middlewares (`2A`)

- [x] 2.1 Implement `backend/crates/rhenium-auth/src/session.rs`: atomic Lua single-login session issuance (`LoginToken` + `LoginUser` + `OnlineTokenIndex`), session lookup/renewal, logout, immediate `revoke_user_sessions(user_id)`, and an internal testable backend seam with offline unit tests.
- [x] 2.2 Implement `backend/crates/rhenium-auth/src/login_guard.rs`: per-username failure lockout (`LoginFailCount`) and per-IP rate limiting (`IpLoginSpeed`) with offline unit tests.
- [x] 2.3 Implement `backend/crates/rhenium-auth/src/middleware.rs`: `CurrentUser`, `OptionalUser`, `require_auth_middleware` (preserving `auth_middleware` export), `optional_auth_middleware`, and internal `AuthenticatedUserId` propagation to `rhenium-api/src/http.rs` for 500 `SystemErrorRecord` context.

## 3. Auth-Batch 3 — RBAC Seed, Four-Tier Router Assembly & OpenAPI Security Contract Sync (`3A` + `4A`)

- [x] 3.1 Update `db/seed/001_init_rbac_languages.sql` to idempotently seed baseline flat API `permission` rows and `role_permission` bindings for all 6 system roles.
- [x] 3.2 Refactor `backend/apps/rhenium-api/src/main.rs` into explicit `public`, `optional_auth`, `authenticated`, and `admin` route tiers, mounting `require_permission_middleware(perm::MONITOR_VIEW)` on `/api/admin/monitor/*`.
- [x] 3.3 Update `backend/apps/rhenium-api/src/openapi.rs` (and protected endpoint `#[utoipa::path]` annotations in `rhenium-submission` / `rhenium-monitor`) with `bearer_auth` + `cookie_auth` security schemes and run `make sync-contracts` to update generated contracts cleanly.

## 4. Auth-Batch 4 — End-to-End Integration Tests, Full Gates & OpenSpec Archive

- [x] 4.1 Add offline `tower::ServiceExt::oneshot` integration tests in `rhenium-api` covering public, optional-auth, authenticated (401/200), admin RBAC (401/403/200), and 500 `SystemErrorRecord` `context.user_id` propagation.
- [x] 4.2 Run full repository quality gates (`make fmt-check`, `make check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo deny check all`, `cargo audit`, `make openspec-check`) and record any known non-blocking baseline debt (`go-judge` privileged dev/prod Compose, unverified live container stack).
- [x] 4.3 Archive `harden-auth-rbac-and-routes` after all batches pass `/code-review` and owner approval.
