# Tasks: Implement `rhenium-contest` Core Domain

## Batch 1: Primitives, Scoreboard Cache TTL & `rhenium-contest` Vertical Modules

- [x] 1.1 Update shared error codes, `ContestRank` TTL, and `rhenium-contest` manifest:
  - Add `ErrorCode::{ContestAccessDenied, ContestNotificationNotFound, ClarificationNotFound}` (403/404/404) and unit tests in `backend/crates/rhenium-core/src/error.rs`.
  - Update `RedisKey::ContestRank(_)` default TTL to `TtlPolicy::Fixed(Duration::from_secs(15))` with unit test in `backend/crates/rhenium-infra/src/cache/keys.rs`.
  - Update `backend/crates/rhenium-contest/Cargo.toml` (drop `ts-rs`, add existing workspace deps `rhenium-auth`, `serde_json`, `time`, `uuid`, `tokio`, `tower`, `tracing`; zero new external crates, zero dependency on `rhenium-user` or `rhenium-problem`).
- [x] 1.2 Implement `rhenium-contest` 6 vertical slices (`shared.rs`, `contest/`, `problem/`, `announcement/`, `clarification/`, `rank/`, `upload/`, `lib.rs`):
  - Implement `shared.rs` (`ContestPhase`, three-tier staff evaluation `FullManage | Collaborator | Viewer`, End-User Contest Content Guard decision logic, `record_admin_operation`, `keyword_pattern`).
  - Implement `contest/` (`optional_auth` hall & overview, `POST /contests/{id}/join` with Argon2id verification, admin list/detail/create/update with no DELETE, `POST /admin/contests/users/resolve`, `contest_user` roster CRUD, `contest_collaborator` update restricted to `FullManage`, targeted `ContestInfo`/`ContestRank`/`ContestProblemLimits` cache invalidation, `operation_log`).
  - Implement `problem/` (`GET /contests/{id}/problems` and `GET /contests/{id}/problems/{seq}` serving hidden contest problems under End-User Contest Content Guard with `COALESCE` limit overrides, `problem_language ∩ contest_language` enabled languages without `compile_command` or `spj_code`).
  - Implement `announcement/` (participant list + `FullManage | Collaborator` create/update/delete on `contest_notification` + `operation_log`).
  - Implement `clarification/` (participant thread creation & follow-ups in `running` phase, staff replies & status transitions `0..=2`, per-side unread counter clearing, non-owner 404 isolation).
  - Implement `rank/` (pure `compute_acm_scoreboard` excluding `CE`/`SE`/`Cancelled`/`SubmittedFailed` penalties + `hide_admin_in_rank` on ranks & First Blood, `GET /contests/{id}/rank` with guard-before-`get_or_load` 15s Singleflight, and `GET /admin/contests/{id}/statistics`).
  - Implement `upload/` (`POST /api/admin/uploads/contest` under `contest:create` or `contest:update` prefix with UUID disk write and `operation_log` orphan cleanup) and `lib.rs` 4 narrow `FromRef` route factories (`contest_optional_routes`, `contest_authenticated_routes`, `admin_routes`, `upload_authenticated_routes`) with complete `#[utoipa::path]` + `security(...)` parity and single-file <= ~320 line discipline.
  - Add Option A test suite `backend/crates/rhenium-contest/tests/contest_core.rs` covering access/staff matrix, validation, pure ICPC scoreboard edge cases, real-tempdir image upload, and real-router `oneshot` auth/RBAC/405 guards.

## Batch 2: `rhenium-api` Assembly, OpenAPI/TS Contract Sync & Full Verification Gates

- [x] 2.1 Assemble `rhenium-contest` routes and OpenAPI schemas in `rhenium-api`:
  - Mount all 4 `rhenium-contest` route factories in `backend/apps/rhenium-api/src/main.rs` and remove legacy `.nest("/api/contest", ...)`.
  - Remove `ping_contest` and `ContestSummaryDto` from `backend/apps/rhenium-api/src/openapi.rs`, and register all 26 contest operations and DTO/form schemas (0 dangling `$ref`, 0 untyped `Value`, no duplicate `EmptyResponse`).
  - Extend `backend/apps/rhenium-api/src/router_tests.rs` mounting all 4 real `rhenium-contest` factories to verify anonymous 401, insufficient-permission 403 before DB extraction, `DELETE /api/admin/contests/1` 405 even for `sysadmin`, and 26-operation OpenAPI security parity + legacy removal assertions.
- [x] 2.2 Synchronize contracts and pass full workspace verification gates:
  - Run `make sync-contracts` (removing obsolete `contracts/ts/ContestSummaryDto.ts`, updating `contracts/ts/ErrorCode.ts`, `contracts/openapi.json` [97 operations], `frontend/src/api/generated/schema.d.ts`).
  - Pass `make fmt-check`, `make check`, workspace `--all-targets --all-features --locked` Clippy `-D warnings`, `make openspec-validate`, and `git diff --check`.
