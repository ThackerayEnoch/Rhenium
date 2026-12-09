# Proposal

## Why

Rhenium's core infrastructure, authentication primitives, RBAC engine, four-tier router, and TOML configuration system are complete, but `rhenium-user` currently contains only a `/api/user/ping` placeholder. Implementing the core `rhenium-user` domain (Group A) replaces the legacy Java `auth-server` and core `user-service` endpoints while eliminating documented legacy security and consistency defects (cache IDOR on profiles, stale online sessions after ban/role change, hardcoded default passwords, `KEYS *` online scans, missing `sysadmin` hierarchy protection, and stale daily IP-strategy expiry).

## What Changes

- **Authentication & Self-Service Lifecycle (`user-auth-lifecycle`)**:
  - `POST /api/auth/login`: username/password authentication with `LoginGuard` rate/lockout protection, transparent Argon2id rehash on legacy BCrypt/MD5 matches, live `user_ip_strategy` enforcement, `login_log` audit recording, single-login `SessionStore` issuance, and **pure `HttpOnly; SameSite=Lax` Cookie** delivery (`Set-Cookie: Authorization=...`, **never returning the token in JSON**).
  - `POST /api/auth/register`: self-registration gated by `system_config('auth.policy')` (`allow_register`, `require_student_no`), atomic creation of `user_account` (`password_initialized = true`), `user_statistics`, and default `user` role, returning `201 Created` without auto-login.
  - `POST /api/auth/logout`: idempotent Redis session revocation + `Max-Age=0` cookie clearing.
  - `GET /api/users/me`, `PUT /api/users/me`, `PUT /api/users/me/password`, `PUT /api/users/me/password/first`: full personal view, whitelisted profile/nickname (`user:update:nickname`)/email update with cache invalidation, self password change (revoking session & clearing cookie), and first-time password initialization (preserving session via `KEEPTTL`).
- **Public Profile & Global Ranking (`user-profile-and-ranking`)**:
  - `GET /api/users/{id}`: strictly sanitized public profile (zero `email`/`student_no`/`is_disabled`/`expire_at`) with stats and rank, backed by `RedisKey::UserProfile` cache without IDOR risk.
  - `GET /api/users/rank`: paginated global solved ranking backed by `user_statistics` covering index and `RedisKey::UserRankPage` (15s TTL).
- **Admin User Management (`user-admin-management`)**:
  - `GET /api/admin/users`, `POST /api/admin/users`, `POST /api/admin/users/import`, `PUT /api/admin/users/{id}` (nickname, disable, expire_at, explicit password reset).
  - **No user deletion endpoint**: system-wide invariant prohibits deleting users, problems, and contests; accounts are disabled or expired instead.
  - **No hardcoded default password or `"reset"` magic string**: admin creation/reset requires explicit strong passwords; batch import accepts explicit passwords or generates one-time random strong passwords returned in the response, and rejects duplicate usernames atomically without silently overwriting existing users.
  - Immediate online session revocation on disable, past expiry, or password reset; target user cache invalidation; same-transaction `operation_log` recording.
- **RBAC Management & Dead Permission Cleanup (`rbac-authorization`)**:
  - Remove dead `user:delete`, `problem:delete`, and `contest:delete` permission codes from `rhenium-auth/src/rbac.rs` and `db/seed/001_init_rbac_languages.sql` (34 active flat API permissions).
  - Admin RBAC endpoints: `GET /api/admin/roles`, `GET /api/admin/roles/{id}/permissions`, `PUT /api/admin/roles/{id}/permissions`, `GET /api/admin/roles/{id}/users`, `PUT /api/admin/users/{id}/roles` (multi-role replacement), `GET /api/admin/permissions`.
  - Enforce `sysadmin` hierarchy protection (only `sysadmin` may assign/revoke `sysadmin`/`admin`; cannot strip the last `sysadmin`; built-in system roles and code-defined permissions cannot be deleted or renamed in code) and immediately revoke online sessions of all affected users on role or role-permission changes.
- **Online Sessions, Login Audit & User IP Whitelist (`user-security-audit`, `auth-session`, `service-configuration`)**:
  - Add `[auth.session].cookie_secure` (`AUTH_SESSION_COOKIE_SECURE`, default `false`) to `ApiConfig` and `config/api.example.toml`.
  - Extend `AuthSession` with optional `login_ip` and `login_at` metadata and add `SessionStore::list_online_sessions` backed by `OnlineTokenIndex` ZSET (never `KEYS *`).
  - Admin endpoints: `GET /api/admin/online-users`, `DELETE /api/admin/online-users/{user_id}`, `GET /api/admin/login-logs`, `GET /api/admin/login-logs/stats`, `GET/PUT /api/admin/users/{id}/ip-strategy`, `POST /api/admin/ip-strategies/import/parse`, `POST /api/admin/ip-strategies/import` (canonical CIDR validation with zero host bits + live expiry check).
- **Routing & Contract Synchronization**:
  - **BREAKING** (internal placeholder removal): Replace placeholder `/api/user/ping` with structured `/api/auth/*`, `/api/users/*`, and `/api/admin/*` routes mounted across `rhenium-api`'s four tiers, register all handlers/DTOs in OpenAPI (`utoipa`), and run `make sync-contracts`.

### Out of Scope

- Group B site-operations features (`notice`, `issue`/`issue_comment`, `system_config` admin CRUD, and avatar/site image upload) — deferred to Phase 2 of `rhenium-user`.
- User, problem, or contest deletion endpoints (permanently disallowed by domain policy).
- Legacy `hustojLogin` PHP session/secondary-MySQL runtime migration, `tianai-captcha` slider verification, and `ip2region` offline geo-IP lookup.
- Legacy Phase-1 removed modules (`group`, `mail`, `remote_judge_account`) and contest-owned notifications/clarifications (`rhenium-contest`).

## Capabilities

### New Capabilities

- `user-auth-lifecycle`: Username/password login with pure HttpOnly cookie delivery, self-registration gated by `auth.policy`, logout, personal `/me` profile/password/first-password flows.
- `user-profile-and-ranking`: Sanitized public user profile view and global solved-problem ranking backed by `user_statistics`.
- `user-admin-management`: Administrative user listing, single creation, atomic batch import, profile/status/expiry/password updates with immediate session revocation and operation audit logging, without user deletion.
- `user-security-audit`: ZSET-backed online session listing and kick, cursor-paginated login audit logs with daily summary stats, and per-user IP login strategy / CIDR whitelist management and import.

### Modified Capabilities

- `service-configuration`: Add `[auth.session].cookie_secure` (`AUTH_SESSION_COOKIE_SECURE`, default `false`) to `ApiConfig` and `config/api.example.toml`.
- `auth-session`: Store `login_ip` and `login_at` on `AuthSession` and support paginated online session listing via `OnlineTokenIndex` ZSET without `KEYS *`.
- `rbac-authorization`: Remove unused `user:delete`, `problem:delete`, and `contest:delete` permission codes (34 active codes) and define admin multi-role assignment, role-permission update, `sysadmin` hierarchy/last-sysadmin protection, and immediate session revocation for affected users.

## Impact

- **Crates & Binaries**: `rhenium-infra` (`config`), `rhenium-auth` (`lib`, `session`, `rbac`), `rhenium-user` (full vertical-slice modules: `auth`, `profile`, `admin`, `rbac`, `security`, `ip_policy`, `audit`), `rhenium-api` (`main`, `openapi`, `router_tests`).
- **Config, DB Seed & Docs**: `config/api.example.toml`, `.env.example`, `db/seed/001_init_rbac_languages.sql` (removing 3 dead permissions), `GLOSSARY.md`.
- **Contracts**: `contracts/openapi.json`, `contracts/ts/`, and `frontend/src/api/generated/schema.d.ts` updated via `make sync-contracts`. No SQL migration schema changes (`0001_init.sql` already defines all required tables and indexes).
