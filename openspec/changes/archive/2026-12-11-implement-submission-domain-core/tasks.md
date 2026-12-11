# Tasks: Implement `rhenium-submission` Core Domain & `judge.result` Consumer

## Batch 1: Core/Infra Primitives & `rhenium-submission` Vertical Slices

- [x] 1.1 Update shared judge wire contracts, submission rate-limit config/keys, and MQ delivery helper:
  - Add integer `utoipa::ToSchema` to `JudgeStatus`, extend `InternalJudgeTask` (code, language/compile metadata, judge mode/SPJ, enabled testcase file specs without file bytes) and `InternalJudgeResult` (`cases: Vec<InternalJudgeCaseResult>`), remove legacy `JudgeTaskMessage` in `backend/crates/rhenium-core/src/{judge.rs,lib.rs}`, and update `backend/apps/rhenium-judger/src/main.rs` to reference `InternalJudgeTask`.
  - Add `SubmissionConfig` (`cooldown_secs = 3`, `max_per_minute = 20`, env `SUBMISSION_COOLDOWN_SECS`/`SUBMISSION_MAX_PER_MINUTE`) to `ApiConfig` in `backend/crates/rhenium-infra/src/config.rs`, `config_tests.rs`, and `config/api.example.toml` (`JudgerConfig` rejects `[submission]`).
  - Add `RedisKey::SubmissionCooldown(UserId)` / `SubmissionMinuteWindow(UserId)` and atomic Lua `CacheClient::check_submission_rate_limit` in `backend/crates/rhenium-infra/src/cache/{keys.rs,client.rs,client_tests.rs}`.
  - Expose `MqConsumer::next_delivery` in `backend/crates/rhenium-infra/src/mq.rs` using existing locked `futures-lite = "2.6.1"` in `backend/Cargo.toml` and `backend/crates/rhenium-infra/Cargo.toml` (zero new crate downloads).
- [x] 1.2 Implement `rhenium-submission` vertical slices (`shared.rs`, `submit/`, `query/`, `rejudge/`, `consumer/`, `lib.rs`) and Option A test suite:
  - Update `backend/crates/rhenium-submission/Cargo.toml` (drop `ts-rs`, use existing workspace deps only, zero dependency on `rhenium-user`, `rhenium-problem`, or `rhenium-contest`).
  - Implement `shared.rs` (contest phase/staff access helpers, detail visibility policy, `record_admin_operation`).
  - Implement `submit/` (`POST /api/submissions`: validation `1..=65_536` UTF-8 bytes, per-user rate limit, practice/contest admission & language intersection, enabled testcase guard, `COALESCE` effective limits, commit -> `JudgePendingQueue` + `JudgeStatusCache` -> confirmed `judge.task` publish, `SubmittedFailed` + `503` fallback).
  - Implement `query/` (`GET /api/submissions` cursor-paginated list with practice/contest isolation, `GET /api/submissions/{id}` with `code_share`/`open_case_result`/`error_message` gating, `GET /api/submissions/{id}/status` lightweight poll with `queue_ahead`).
  - Implement `rejudge/` (`POST /api/admin/rejudge`: 4 scopes with `<= 5000` cap, ownership guard, transactional reset + `judge_version + 1` + `submission_case` clear + idempotent `COUNT(*) FILTER` recalculation of `problem_statistics`, `user_solved_problem`, `user_statistics`, `operation_log`, cache invalidation, and task re-dispatch).
  - Implement `consumer/` (`judge.result` manual-ack consumer + pure state/decision helpers + single-transaction CAS terminal claim, `submission_case` upsert, atomic statistics updates, post-commit cache invalidation, DLQ rejection for malformed/unknown messages, `SystemErrorLogger` integration).
  - Implement `lib.rs` 3 narrow `FromRef` route factories (`submission_optional_routes`, `submission_authenticated_routes`, `admin_routes`) with complete `#[utoipa::path]` + `security(...)` parity and single-file `<= ~320` line discipline, plus `backend/crates/rhenium-submission/tests/submission_core.rs`.

## Batch 2: `rhenium-api` Assembly, Consumer Wiring, Contract Sync & Full Gates

- [x] 2.1 Assemble `rhenium-submission` routes, `judge.result` background consumer, and OpenAPI schemas in `rhenium-api`:
  - Wire `SubmissionConfig` into `AppState` (`FromRef`), mount all 3 `rhenium-submission` route factories in `backend/apps/rhenium-api/src/main.rs`, remove legacy `.nest("/api/submission", ...)`, and spawn/gracefully-drain `rhenium_submission::spawn_judge_result_consumer(...)` alongside `shutdown_signal()`.
  - Remove `ping_submission` and `JudgeTaskMessage` from `backend/apps/rhenium-api/src/openapi.rs`, and register `JudgeStatus`, `CursorPageData`, all 5 submission/rejudge operations, and DTO/request schemas (0 dangling `$ref`, 0 untyped `Value`).
  - Extend `backend/apps/rhenium-api/src/router_tests.rs` mounting all 3 real `rhenium-submission` factories to verify anonymous 401 on `POST /api/submissions`, `POST /api/admin/rejudge`, and `GET /api/submissions?mine=true`, `user`/`collaborator` 403 `PERM_FORBIDDEN` (`pool_extractions == 0`) on `POST /api/admin/rejudge`, OpenAPI security parity across 101 operations, and removal of `/api/submission/ping` and `JudgeTaskMessage`.
- [x] 2.2 Synchronize contracts and pass full workspace verification gates:
  - Run `make sync-contracts` (removing obsolete `contracts/ts/JudgeTaskMessage.ts`, updating `contracts/openapi.json` [101 operations] and `frontend/src/api/generated/schema.d.ts`).
  - Pass `make fmt-check`, `make check`, workspace `--all-targets --all-features --locked` Clippy `-D warnings`, offline `cargo deny` & `cargo audit`, `make openspec-validate`, and `git diff --check`.
