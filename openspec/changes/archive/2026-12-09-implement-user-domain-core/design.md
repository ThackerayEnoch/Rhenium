# Design

## Context

See [proposal.md](proposal.md) for motivation and [GLOSSARY.md](../../../GLOSSARY.md) for domain terms.

Rhenium's foundational modules are already in place:
- `rhenium-core`: `UserId`, `ErrorCode`, `AppError`, `ApiResponse<T>`, `PageQuery`, `CursorPageQuery`, `RequestContext`, UTC `OffsetDateTime`.
- `rhenium-infra`: `PgPool`, `in_transaction`, `classify_sqlx_error`, `CacheClient` (L1 Moka + Redis L2 + `RedisKey`), `ApiConfig` / `SessionConfig` / `LoginGuardConfig` / `PasswordPolicyConfig`.
- `rhenium-auth`: `password` (Argon2id + legacy BCrypt/MD5 rehash + `validate_strong_password_with_policy`), `SessionStore` (single-login Lua + `OnlineTokenIndex` ZSET + `InMemory` adapter), `LoginGuard`, `PolicyGuard`, `CurrentUser` / `OptionalUser`, `require_auth_middleware` / `require_permission_middleware`.
- `rhenium-api`: four-tier router (`public`, `optional_auth`, `authenticated`, `admin`), `AppState` with `FromRef` substates, `HttpGovernance`, `utoipa` OpenAPI + `make sync-contracts`.

All required PostgreSQL tables already exist in `db/migrations/0001_init.sql` (`user_account`, `user_statistics`, `role`, `permission`, `role_permission`, `user_role`, `user_ip_strategy`, `user_ip_whitelist`, `login_log`, `operation_log`, `system_config`).

## Goals / Non-Goals

**Goals:**
- Deliver deep, vertically sliced modules in `rhenium-user` covering Group A (auth lifecycle, public profile & global ranking, admin user provisioning/import/updates, RBAC management, online sessions, login audit logs, and user IP login strategy/CIDR whitelists).
- Enforce pure `HttpOnly; SameSite=Lax` cookie session delivery on login (never exposing raw session tokens in JSON), with configurable `cookie_secure` (`false` in HTTP dev, `true` in HTTPS prod).
- Enforce strict compile-time DTO isolation (`PublicUserProfileDto` vs `CurrentUserDto` vs `AdminUserItemDto`) so private fields cannot leak into public responses or Redis caches.
- Guarantee immediate online session revocation on disable, past expiry, password reset, self password change, role assignment change, and role-permission updates.
- Guarantee zero user deletion endpoints and remove dead `*:delete` permission codes across code and SQL seed.
- Keep pure domain logic (IP CIDR parsing/matching/live expiry evaluation, username/profile validation, hierarchy guards, cookie header formatting, random strong password generation) cleanly testable offline without live PostgreSQL/Redis.

**Non-Goals:**
- No Group B endpoints (`notice`, `issue`, `system_config` admin CRUD, avatar/site image uploads).
- No new third-party Cargo crates (`ip2region`, `ipnet`, captcha SDKs) — all required primitives are built with workspace crates and Rust `std::net`.
- No database schema migrations (`0001_init.sql` already defines all tables and indexes).

## Architecture & Deep Module Design

### 1. Module Layout & Seams in `rhenium-user`

Following `codebase-design` principles (small **Interface**, deep **Implementation**, clean **Seam**, strong **Locality**):

```text
backend/crates/rhenium-user/src/
├── lib.rs         # External Seam: public_routes<S>(), authenticated_routes<S>(), admin_routes<S>(), re-exports
├── dto.rs         # Strict view-isolated DTOs (PublicUserProfileDto, CurrentUserDto, AdminUserItemDto, etc.)
├── auth.rs        # Login, Register, Logout, cookie builder/clearer, auth.policy reader
├── profile.rs     # /me read/update, password change, first-password init, public profile, global ranking
├── admin.rs       # Admin user list, single create, atomic batch import, update/disable/expire/reset
├── rbac.rs        # Roles list, role permissions get/put, role members, user multi-role replace, permissions list
├── security.rs    # Online sessions list/kick, cursor login logs + daily stats, IP strategy CRUD & batch import
├── ip_policy.rs   # Pure deep Module: canonical IpCidr parser/validator, private/public classifier, live policy evaluator
└── audit.rs       # Single Locality helpers: record_operation_log(&mut Tx, ...), record_login_log(&PgPool, ...)
```

- **External Seam (`FromRef<S>`)**: `rhenium-user` route factories stay generic over `S: Clone + Send + Sync + 'static` requiring only `PgPool`, `CacheClient`, `SessionStore`, `LoginGuard`, `PasswordPolicyConfig`, and `SessionConfig` via `FromRef<S>`. `rhenium-user` never depends on `rhenium-api` or any sibling domain crate.
- **Pure Internal Modules for Offline Testability**:
  - `ip_policy.rs` holds pure functions (`IpCidr::parse_canonical`, `is_private_ip`, `evaluate_ip_login_policy`) with zero I/O, enabling exhaustive unit testing of IPv4/IPv6 CIDR host-bit checks, `PRIVATE_ONLY`/`PUBLIC_ONLY`/`ALL`, `ALLOW_ALL`/`DENY_ALL`/`WHITELIST`, and live `expire_at <= now` bypass.
  - `auth.rs` / `admin.rs` / `rbac.rs` expose pure validation & policy helpers (username validation, cookie header formatting, random strong password generation meeting `PasswordPolicyConfig`, batch duplicate detection, and `sysadmin` hierarchy checks) testable offline, paired with `rhenium-api` offline four-tier `oneshot` router tests.

### 2. Complete REST Interface Map

| Tier | Method & Path | Permission / Guard | Core Behavior & Side Effects |
| :--- | :--- | :--- | :--- |
| Public | `POST /api/auth/login` | `LoginGuard` (IP + username) | Verify creds (Argon2id + silent rehash), check active/not expired, live `user_ip_strategy` check (`403 AuthIpBlocked`, no lockout increment), `login_log`, single-login `SessionStore` issue with `login_ip`/`login_at`, `Set-Cookie: Authorization=<tok>; HttpOnly; SameSite=Lax; Path=/; Max-Age=<ttl>[; Secure]`, JSON omits raw token |
| Public | `POST /api/auth/register` | `system_config('auth.policy')` | Enforce `allow_register` (`403`) & `require_student_no`, validate username/password, atomic TX (`user_account` + `user_statistics` + `user_role(user)`), `201 Created`, no cookie |
| Public | `POST /api/auth/logout` | Idempotent (reads cookie/bearer) | Revoke token if present, return `200 OK` + `Set-Cookie` clearing `Authorization` (`Max-Age=0`) |
| Public | `GET /api/users/rank` | None | `PageQuery`, ordered `(solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC)`, excludes disabled users, cached under `RedisKey::UserRankPage(page)` |
| Public | `GET /api/users/{id}` | None | Returns `PublicUserProfileDto` only (no email/student_no/status), cached under `RedisKey::UserProfile(id)` |
| Auth | `GET /api/users/me` | `CurrentUser` | Returns `CurrentUserDto` (full personal details + `roles` + `perms` + `password_initialized` + stats) |
| Auth | `PUT /api/users/me` | `CurrentUser` (+ `user:update:nickname` if nickname changed) | Updates `nickname`, `email`, whitelisted `profile` (`school`/`major`/`real_name`/`signature`); invalidates `RedisKey::UserProfile(uid)` after commit |
| Auth | `PUT /api/users/me/password` | `CurrentUser` | Verifies old password, validates new password via `PasswordPolicyConfig`, updates Argon2id hash, revokes session, clears cookie |
| Auth | `PUT /api/users/me/password/first` | `CurrentUser` (`password_initialized == false`) | Rejects if already initialized (`400`), validates new password, sets Argon2id hash + `password_initialized = true`, keeps current session TTL |
| Admin | `GET /api/admin/users` | `user:view:all` | Paginated search (`PageQuery` + optional `keyword`), includes roles, disabled/expiry, last login |
| Admin | `POST /api/admin/users` | `user:create` | Explicit strong password required, atomic TX (`user_account` + `user_statistics` + `user_role(user)` + `operation_log`), `201 Created` |
| Admin | `POST /api/admin/users/import` | `user:create` | Atomic batch insert; rejects intra-batch or DB duplicates with `409 UserAlreadyExists`; generates random strong passwords when omitted (returned once); writes `operation_log` |
| Admin | `PUT /api/admin/users/{id}` | `user:update` + hierarchy guard | Updates nickname/disabled/expire_at/explicit password reset (`password_initialized = false`); blocks non-`sysadmin` from touching `admin`/`sysadmin`; locks & blocks disabling last active `sysadmin`; writes `operation_log`; invalidates `UserProfile(id)`; immediately revokes session if disabled, expired, or password reset |
| Admin | `GET /api/admin/roles` | `role:view` / `role:view:all` | Lists all roles for `role:view:all`/`sysadmin`, or non-`sysadmin`/non-`admin` roles for `role:view` |
| Admin | `GET /api/admin/roles/{id}/permissions` | `role:view:all` | Lists assigned permission codes/details for role |
| Admin | `PUT /api/admin/roles/{id}/permissions` | `role:update` | Rejects mutating `sysadmin` role; validates all permission IDs exist; atomic diff update + `operation_log`; immediately revokes online sessions for all users holding that role |
| Admin | `GET /api/admin/roles/{id}/users` | `role:view:all` | Paginated members of role |
| Admin | `PUT /api/admin/users/{id}/roles` | `role:assign` + hierarchy guard | Multi-role replacement; only `sysadmin` may add/remove `sysadmin`/`admin`; locks & blocks removing last active `sysadmin`; writes `operation_log`; immediately revokes target user's session |
| Admin | `GET /api/admin/permissions` | `perm:view` | Read-only list of active permissions (34 codes) |
| Admin | `GET /api/admin/online-users` | `online:view` | Paginated active sessions from `SessionStore::list_online_sessions` (ZSET, no `KEYS *`), includes `login_ip`, `login_at`, `ttl_secs` |
| Admin | `DELETE /api/admin/online-users/{user_id}` | `online:delete` | Revokes user session immediately + `operation_log` |
| Admin | `GET /api/admin/login-logs` | `login_log:view` | `CursorPageQuery` ordered `id DESC`, optional filters (`username`, `ip`, `is_success`), raw `ip` & `user_agent` |
| Admin | `GET /api/admin/login-logs/stats` | `login_log:view` | Today's UTC `success_count` & `failure_count` |
| Admin | `GET /api/admin/users/{id}/ip-strategy` | `whitelist:view` | Returns `user_ip_strategy` + `user_ip_whitelist` CIDRs |
| Admin | `PUT /api/admin/users/{id}/ip-strategy` | `whitelist:manage` | Validates canonical CIDRs (host bits == 0), upserts strategy + replaces whitelist + writes `operation_log` in one TX |
| Admin | `POST /api/admin/ip-strategies/import/parse` | `whitelist:manage` | Parses & validates candidate usernames and CIDR lists without writing |
| Admin | `POST /api/admin/ip-strategies/import` | `whitelist:manage` | Atomic batch upsert of strategies + whitelists + `operation_log` |

### 3. Key Technical Decisions

1. **Cookie Delivery & `cookie_secure` Config**:
   - Extend `SessionConfig` in `rhenium-infra::config` with `cookie_secure: bool` (default `false`), parsed from `[auth.session].cookie_secure` and overridden by `AUTH_SESSION_COOKIE_SECURE` (trimmed case-insensitive `true`/`false`).
   - Add `FromRef<AppState> for SessionConfig` in `rhenium-api/src/main.rs`.
   - Cookie format on login: `Authorization=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=<token_ttl_secs>` (appending `; Secure` when `cookie_secure == true`).
   - Cookie format on logout & self password change: `Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0` (appending `; Secure` when `cookie_secure == true`).
2. **Online Session Listing (`SessionStore::list_online_sessions`)**:
   - Extend `AuthSession` in `rhenium-auth/src/lib.rs` with `#[serde(default)] pub login_ip: Option<String>` and `#[serde(default)] pub login_at: Option<i64>` (UTC Unix seconds).
   - `SessionStore::list_online_sessions(page: NormalizedPage) -> AppResult<OnlineSessionPage>`:
     - On Redis: `ZREMRANGEBYSCORE rhenium:auth:online_tokens -inf <now>` -> `ZCARD` -> `ZREVRANGEWITHSCORES` for `[offset, offset + limit - 1]` -> pipeline `GET` on each `rhenium:auth:token:{token}` (skipping any stale vanished tokens and computing `ttl_secs = (score - now).max(0)`). Never calls `KEYS *`.
     - On `InMemory`: filters non-expired entries, sorts by `expires_at_unix DESC, token ASC`, slices by `offset`/`limit`.
3. **Zero-Dependency Canonical CIDR Engine (`ip_policy.rs`)**:
   - Bare IPv4 (`192.168.1.10`) normalizes to `192.168.1.10/32`; bare IPv6 (`2001:db8::1`) normalizes to `2001:db8::1/128`.
   - CIDR with prefix `p`: rejects `p > 32` (IPv4) or `p > 128` (IPv6); checks `(addr_bits & !mask) == 0` so non-canonical host bits (like `192.168.1.5/24`) fail fast with `ValidationFailed`.
   - Private classification: IPv4 loopback (`127.0.0.0/8`), RFC1918 (`10/8`, `172.16/12`, `192.168/16`), link-local (`169.254/16`), CGNAT (`100.64/10`); IPv6 loopback (`::1`), ULA (`fc00::/7`), link-local (`fe80::/10`).
   - Evaluation order on login: if `!is_enabled || expire_at.is_some_and(|e| e <= now)` -> allow; else check `ip_scope` -> check family mode (`ALLOW_ALL` / `DENY_ALL` / `WHITELIST` CIDR match) -> on deny return `AppError::biz(ErrorCode::AuthIpBlocked, ...)`.
4. **Concurrency-Safe "Last Active SysAdmin" Guard**:
   - Inside `PUT /api/admin/users/{id}` (when disabling) and `PUT /api/admin/users/{id}/roles` (when removing `sysadmin`), execute `SELECT ua.id FROM user_account ua JOIN user_role ur ON ur.user_id = ua.id JOIN role r ON r.id = ur.role_id WHERE r.code = 'sysadmin' AND ua.is_disabled = FALSE FOR UPDATE OF ua` inside the PostgreSQL transaction, verifying at least one *other* active `sysadmin` remains before mutating.
5. **Removing Dead `*:delete` Permissions**:
   - Remove `USER_DELETE`, `PROBLEM_DELETE`, `CONTEST_DELETE` from `rhenium-auth/src/rbac.rs` and `db/seed/001_init_rbac_languages.sql` (34 active permissions), updating `rbac_tests.rs` anti-drift assertions and `openspec/specs/rbac-authorization/spec.md`.
6. **Admin Router Mounting in `rhenium-api`**:
   - Keep `admin_monitor` (`/api/admin/monitor/*` with `monitor:view`) intact and add `admin_user` (`/api/admin/*` routes from `rhenium-user::admin_routes::<AppState>()`) behind `require_auth_middleware`, with each route group in `rhenium-user::admin_routes` applying its specific `require_permission_middleware(perm::*)` (or handler-level dual-permission check for `GET /api/admin/roles` accepting `role:view` or `role:view:all`).
   - Register all `rhenium-user` paths and DTO schemas in `backend/apps/rhenium-api/src/openapi.rs` and run `make sync-contracts` once in Batch 2.

## Risks / Trade-offs

- **[Offline tests cannot execute real PostgreSQL SQL]** → Keep pure domain logic (CIDR parsing/evaluation, password generation, username/profile validation, hierarchy checks, cookie formatting, `SessionStore::list_online_sessions` InMemory, and four-tier router auth/permission `oneshot` tests) exhaustively covered offline; explicitly document live PostgreSQL/Redis SQL execution as unverified in this offline environment.
- **[`GET /api/users/me` vs `GET /api/users/{id}` Axum routing precedence]** → In Axum 0.8, static routes (`/api/users/me`, `/api/users/rank`) take precedence over dynamic `/{id}` cleanly; still verify via `oneshot` router tests that `/api/users/me` routes to `authenticated` tier (`401` without cookie) while `/api/users/rank` and `/api/users/42` route to `public` tier.
- **[Contract sync diff size]** → Adding ~24 endpoints updates `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` via `make sync-contracts`; run `make verify-contracts` and frontend `vp check` / `vp test` to confirm zero frontend breakage.
- **[Batch session revocation for `PUT /api/admin/roles/{id}/permissions`]** → After committing the DB transaction, fetch all `user_id`s assigned to that role (captured inside the transaction) and revoke each user's active session via `SessionStore::revoke_user_sessions(uid)` (logging warnings if any single Redis call fails without rolling back committed DB changes, or returning an error if Redis is unreachable so admins know revocation failed — returning `AppResult` surfaces failure clearly).
