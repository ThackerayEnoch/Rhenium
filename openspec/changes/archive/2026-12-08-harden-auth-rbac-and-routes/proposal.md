# Proposal: Harden Auth, RBAC, Four-Tier Routing, and OpenAPI Security Contracts

## Why

Before implementing business domain endpoints (users, problems, contests, submissions, and admin operations), Rhenium needs a complete, deny-by-default authentication and authorization foundation. Currently, `rhenium-auth` only provides a minimal `auth_middleware` that loads `AuthSession` from Redis without session lifecycle management, login rate/lockout protection, password hashing, `CurrentUser` / `OptionalUser` extractors, or RBAC/ownership enforcement. Meanwhile, `/api/admin/monitor/*` lacks an admin RBAC guard, `db/seed/001_init_rbac_languages.sql` seeds the 6 roles without `permission` / `role_permission` entries, and `contracts/openapi.json` does not declare security schemes or security requirements for protected endpoints (a documented mismatch in `openspec/specs/api-semantics/spec.md`).

## What Changes

- **Password Hashing & Legacy Compatibility (`password-hashing`)**: Add `PasswordHasher` in `rhenium-auth` defaulting all new writes to `Argon2id` (PHC `$argon2id$...`), while read-only verifying legacy `{bcrypt}` / bare `$2a$`/`$2b$`/`$2y$`, legacy HustOJ/UJNOJ `{md5}` (`Base64(SHA1_raw(MD5_hex(pw) || salt4) || salt4)`), and bare 32-hex MD5 with constant-time comparison and `VerifyOutcome::VerifiedNeedsRehash` for silent migration on login. Isolate CPU-bound hashing/verification on `tokio::task::spawn_blocking`.
- **Single-Login Session Store, Login Risk Controls & Extractors (`auth-session`)**: Add `SessionStore` using atomic Redis Lua single-login issuance (`LoginToken` + `LoginUser` + `OnlineTokenIndex` ZSet), immediate revocation by `UserId` (fixing legacy stale-permission bugs), `LoginGuard` (`LoginFailCount` lockout + `IpLoginSpeed` rate limit), and `CurrentUser` / `OptionalUser` Axum extractors plus `require_auth_middleware` / `optional_auth_middleware` (also propagating authenticated `user_id` into HTTP 500 `SystemErrorRecord` context).
- **Flat API RBAC `PolicyGuard` & Idempotent Seed (`rbac-authorization`)**: Define role constants aligned with `db/seed/001_init_rbac_languages.sql`, centralized flat `module:action[:scope]` permission codes, `PolicyGuard` (exact/prefix permission matching, explicit `sysadmin` override, resource-ownership guard `require_owner_or_permission`), declarative route-layer RBAC middleware, and idempotent `permission` / `role_permission` seed rows in `db/seed/001_init_rbac_languages.sql`.
- **Four-Tier Routing & OpenAPI Security Parity (`api-semantics` delta)**: Organize `rhenium-api` into explicit `public`, `optional_auth`, `authenticated`, and `admin` route tiers; guard `/api/admin/monitor/*` with `monitor:view`; declare `bearer_auth` and `cookie_auth` security schemes and route-level `security(...)` requirements in `openapi.rs`; and regenerate contracts via `make sync-contracts`.

## Scope & Out-of-Scope

**In Scope:**
- `rhenium-auth` modules (`password`, `rbac`, `session`, `login_guard`, `middleware`) and workspace cryptographic dependencies passing `cargo deny` and `cargo audit` with zero exemptions.
- `db/seed/001_init_rbac_languages.sql` idempotent `permission` and `role_permission` seeds.
- `rhenium-api` four-tier route assembly, `/api/admin/monitor/*` RBAC guard, `http.rs` `user_id` context attachment for 500 error logs, `openapi.rs` security metadata, and `make sync-contracts` output (`contracts/openapi.json`, `contracts/ts/`, `frontend/src/api/generated/schema.d.ts`).
- Offline unit tests and `tower::ServiceExt::oneshot` HTTP integration tests.

**Out of Scope:**
- Business endpoints (`/api/auth/login`, `/api/auth/register`, user/problem/contest/submission CRUD).
- `go-judge` sandbox security settings, Compose privileges, or judger `/internal/compile-*` handlers.
- Live Docker container smoke tests (owned separately by operator).

## Affected Capabilities

- **Modified**: `api-semantics`
- **Added**: `password-hashing`, `auth-session`, `rbac-authorization`
