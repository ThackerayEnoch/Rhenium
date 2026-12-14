# Change: Enable `rhenium-api` Live Runtime Integration, Initial SysAdmin Bootstrap, E2E Verification, and Frontend API Client

## Why

All four completed backend domain crates (`rhenium-user`, `rhenium-problem`, `rhenium-contest`, `rhenium-submission` plus its background `judge.result` consumer) are already wired into `rhenium-api` (80 paths / 101 operations / 196 schemas), yet the assembled binary has never been booted and exercised end-to-end against real PostgreSQL 16, Redis 7, and RabbitMQ 3.13. Four concrete gaps currently block starting frontend development against a live `rhenium-api`:

1. **No initial administrator bootstrap**: `db/seed/001_init_rbac_languages.sql` seeds roles, permissions, system configs, and languages, but creates no `sysadmin` account, while public registration only grants the `user` role.
2. **Storage base directories are not prepared at API startup**: `rhenium-api` validates `StoragePaths` on startup but never invokes `StoragePaths::ensure_base_dirs()`, deferring filesystem permission errors until the first upload or testcase write.
3. **Zero live E2E HTTP integration coverage**: all 243 existing Rust tests run offline without real PostgreSQL/Redis/RabbitMQ, leaving non-macro `sqlx::query` statements, Redis Lua scripts, RabbitMQ topology + `judge.result` callback ingestion, and multi-domain HTTP flows unverified at runtime.
4. **Placeholder frontend API client**: `frontend/src/api/client.ts` is still a comment placeholder rather than an `openapi-fetch` client bound to `frontend/src/api/generated/schema.d.ts` with `credentials: 'include'`.

## What Changes

- **Env-only Bootstrap SysAdmin Config (`rhenium-infra`)**: Extend `ApiConfig` with optional `bootstrap_admin: Option<BootstrapAdminConfig>` loaded exclusively from `RHENIUM_BOOTSTRAP_ADMIN_USERNAME` and `RHENIUM_BOOTSTRAP_ADMIN_PASSWORD` (strictly forbidden in TOML files and redacted in `Debug` output). Reject partial configuration (only one variable set or blank).
- **Idempotent SysAdmin Bootstrap (`rhenium-user`)**: Add `rhenium_user::bootstrap_sysadmin(...)` that serializes on the `sysadmin` role row (`lock_sysadmin_role`), skips without mutation if any active `sysadmin` already exists, hashes the password via `rhenium-auth` outside the DB transaction, rejects conflicting existing usernames rather than silently elevating them, and creates the initial `sysadmin` account + `user_statistics` + `user_role` atomically.
- **API Startup Preparation (`rhenium-api`)**: During `rhenium-api` startup, initialize storage base directories via `spawn_blocking` (`StoragePaths::ensure_base_dirs()`) and execute optional `bootstrap_sysadmin(...)` after connecting to PostgreSQL/Redis/RabbitMQ and before binding the HTTP listener.
- **Live Black-Box HTTP E2E Suite (`rhenium-api`) & Runtime Bug Fixes**: Add `backend/apps/rhenium-api/tests/live_e2e.rs` (`#[ignore = "requires live PostgreSQL, Redis, and RabbitMQ"]`) that boots the actual `rhenium-api` binary against live PostgreSQL 16 + Redis 7 + RabbitMQ 3.13, runs end-to-end HTTP flows across Health/OpenAPI, Cookie Auth & RBAC, User/Admin/Notice/Issue/Config/Upload, Problem/Tag/Language/Testcase/ZIP, Contest/Join/Lineup/Announcement/Clarification/Rank, and Submission + simulated `judge.result` MQ callback + Rejudge, and fix any runtime/SQL bugs uncovered during live execution without altering frozen public HTTP contracts.
- **Typed Frontend API Client (`frontend`)**: Wire `frontend/src/api/client.ts` with `openapi-fetch` (`createClient<paths>`) using `baseUrl: ''` (with optional `VITE_API_ORIGIN` override) and `credentials: 'include'`, plus unit tests in `frontend/src/api/client.test.ts` and live proxy smoke verification.

## Impact

- **Affected OpenSpec Capabilities**:
  - `service-configuration` (MODIFIED / ADDED: env-only bootstrap admin configuration)
  - `service-startup` (MODIFIED / ADDED: storage base-dir preparation and idempotent initial `sysadmin` bootstrap before listening)
- **Public HTTP Contract**: Zero breaking changes; OpenAPI stays at **80 paths / 101 operations / 196 schemas**.
- **Dependencies**: Zero new crates in `backend/Cargo.lock`; zero new npm packages in `frontend/pnpm-lock.yaml`.
- **Non-Goals**: Does not implement `rhenium-judger` (`go-judge` execution) or `rhenium-monitor` business endpoints; does not alter `go-judge` security posture.
