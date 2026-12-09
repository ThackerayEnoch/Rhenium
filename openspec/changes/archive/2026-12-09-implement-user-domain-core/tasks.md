# Tasks

## 1. Auth & User Core Foundation Slice (Config, Auth Primitives, RBAC Cleanup, Auth/Profile/Ranking & IP Policy)

- [x] 1.1 Extend `SessionConfig` in `backend/crates/rhenium-infra/src/config.rs` with `cookie_secure: bool` (default `false`, TOML `[auth.session].cookie_secure`, env `AUTH_SESSION_COOKIE_SECURE`), update `config/api.example.toml`, `.env.example`, `config_tests.rs`, and `tests/config_loading.rs`; verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra --locked`.
- [x] 1.2 Extend `AuthSession` in `backend/crates/rhenium-auth/src/lib.rs` with `#[serde(default)] login_ip: Option<String>` and `#[serde(default)] login_at: Option<i64>`, implement `SessionStore::list_online_sessions` backed by `OnlineTokenIndex` ZSET (never `KEYS *`) with `InMemory` parity in `session.rs`, remove dead `user:delete`, `problem:delete`, and `contest:delete` from `rbac.rs` and `db/seed/001_init_rbac_languages.sql` (34 active permissions), and update `session_tests.rs` & `rbac_tests.rs`; verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-auth --locked`.
- [x] 1.3 Implement `rhenium-user` core modules (`dto.rs`, `ip_policy.rs`, `audit.rs`, `auth.rs`, `profile.rs`): pure canonical IPv4/IPv6 CIDR parser & live `user_ip_strategy` evaluator, `POST /api/auth/login` (pure `HttpOnly; SameSite=Lax` cookie, no token in JSON, `LoginGuard`, transparent Argon2id rehash, live IP policy, `login_log`), `POST /api/auth/register` (`auth.policy`, atomic TX, `201 Created`, no cookie), `POST /api/auth/logout`, `GET/PUT /api/users/me`, `PUT /api/users/me/password`, `PUT /api/users/me/password/first`, `GET /api/users/{id}` (strictly sanitized public profile), and `GET /api/users/rank` (global ranking + `UserRankPage` cache); add Option A unit/black-box tests covering pure policies, cookie formatting, validation, and DTO sanitization; verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-user --locked`.

## 2. Admin User, RBAC & Security Audit Slice + API Wiring, Contract Sync & Full Gates

- [x] 2.1 Implement `rhenium-user` administrative modules (`admin.rs`, `rbac.rs`, `security.rs`, `lib.rs`): `GET/POST /api/admin/users`, `POST /api/admin/users/import` (atomic duplicate rejection + one-time strong password generation), `PUT /api/admin/users/{id}` (explicit password reset, `sysadmin` hierarchy & last-`sysadmin` lock, `operation_log`, profile cache invalidation, immediate session revocation, no user deletion endpoint), RBAC endpoints (`GET /api/admin/roles`, `GET/PUT /api/admin/roles/{id}/permissions`, `GET /api/admin/roles/{id}/users`, `PUT /api/admin/users/{id}/roles` multi-role replace with immediate affected-user session revocation, `GET /api/admin/permissions`), online session endpoints (`GET /api/admin/online-users`, `DELETE /api/admin/online-users/{user_id}`), login log endpoints (`GET /api/admin/login-logs`, `GET /api/admin/login-logs/stats`), and IP strategy CRUD + batch parse/import (`GET/PUT /api/admin/users/{id}/ip-strategy`, `POST /api/admin/ip-strategies/import/parse`, `POST /api/admin/ip-strategies/import`), with Option A unit and black-box tests in `rhenium-user`; verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-user --locked`.
- [x] 2.2 Wire `rhenium-user` (`public_routes`, `authenticated_routes`, `admin_routes`) and `FromRef<AppState> for SessionConfig` into `backend/apps/rhenium-api/src/main.rs` (removing placeholder `/api/user/ping`), register all new paths and DTO schemas with proper `cookie_auth`/`bearer_auth` OpenAPI security annotations in `backend/apps/rhenium-api/src/openapi.rs`, add offline four-tier `oneshot` routing & permission-guard regression tests in `backend/apps/rhenium-api/src/router_tests.rs`, and run `make sync-contracts` to regenerate `contracts/openapi.json`, `contracts/ts/`, and `frontend/src/api/generated/schema.d.ts`.
- [x] 2.3 Verify Option A inline test size compliance (`<= 150` lines for all inline `#[cfg(test)] mod tests`) and run full repository quality & security gates from repo root:
  - `make fmt-check`
  - `make check`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings`
  - `cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph all`
  - `cargo audit --file backend/Cargo.lock`
  - `make openspec-validate`
  Report unchanged known baseline debt honestly (`go-judge` `privileged: true` and dev `5050:5050`, unauthenticated `rhenium-judger` `/internal/compile-*`, live PostgreSQL/Redis/Docker runtime not executed offline, `JudgeTaskMessage` remaining in OpenAPI schemas).

## Workflow follow-up

- Complete dual-axis `/code-review` (Standards + Spec) with `APPROVE` verdict on Batch 1 and Batch 2.
- Sync delta specs and archive `implement-user-domain-core` after explicit Owner approval.
- Run `make openspec-validate` and `make openspec-archived` after archiving.
