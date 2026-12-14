## 1. Configuration, Bootstrap SysAdmin & Startup Preparation

- [x] 1.1 Add env-only `BootstrapAdminConfig` (with password-redacting `Debug`) to `rhenium-infra::config::ApiConfig` with unit tests covering unset, valid, partial/blank failure, TOML rejection, and debug redaction; document commented vars in `.env.example`.
- [x] 1.2 Implement idempotent `rhenium_user::bootstrap_sysadmin(...)` in `rhenium-user/src/bootstrap.rs` (reusing username/password validation, Argon2 hashing outside transaction, `lock_sysadmin_role` + `active_sysadmins`, conflict refusal, and atomic account/stats/role insert) with unit tests.
- [x] 1.3 Wire `StoragePaths::ensure_base_dirs()` (via `spawn_blocking`) and optional `bootstrap_sysadmin(...)` into `backend/apps/rhenium-api/src/main.rs` before HTTP binding.

## 2. Live Black-Box HTTP E2E Suite & Runtime Fixes

- [x] 2.1 Add `[dev-dependencies]` (workspace crates only) to `backend/apps/rhenium-api/Cargo.toml` and implement `backend/apps/rhenium-api/tests/live_e2e.rs` (`#[ignore = "requires live PostgreSQL, Redis, and RabbitMQ"]`) covering all 6 E2E journeys against the real `rhenium-api` binary.
- [x] 2.2 Run the live E2E suite against real PostgreSQL 16 + Redis 7 + RabbitMQ 3.13 (after applying `db/migrations` and `db/seed/001_init_rbac_languages.sql`), diagnose and fix any runtime/SQL/cache/MQ bugs uncovered (with regression tests), and verify graceful shutdown + bootstrap idempotency on restart.

## 3. Typed Frontend API Client & Full Verification Gates

- [x] 3.1 Implement typed `openapi-fetch` client with `credentials: 'include'` and `baseUrl: ''` in `frontend/src/api/client.ts` plus Vitest unit tests in `frontend/src/api/client.test.ts`, and verify a live request against the running `rhenium-api`.
- [x] 3.2 Run full quality gates (`make fmt-check`, `make check`, workspace Clippy `--all-targets --all-features -- -D warnings`, `make openspec-validate`, live E2E `--ignored` suite, and `git diff --check`) and deliver complete evidence for dual-axis audit.
