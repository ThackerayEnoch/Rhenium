# Change Proposal: Implement `rhenium-submission` Core Domain & `judge.result` Consumer

## Why
Steps 1–5 delivered core infrastructure, authentication/RBAC, user management, problem catalog/testcases, and ACM contests, leaving `rhenium-submission` as a single `/api/submission/ping` placeholder. Without real submission ingestion, visibility enforcement, rejudge with idempotent statistics recalculation, and the `judge.result` RabbitMQ callback consumer, users cannot submit code and the OJ evaluation loop cannot update `submission`, `submission_case`, `problem_statistics`, `user_solved_problem`, `user_statistics`, or contest scoreboards.

## What Changes
1. **Shared Judge & Rate-Limit Primitives (`rhenium-core`, `rhenium-infra`)**:
   - Derive `utoipa::ToSchema` (integer `i16`) on `JudgeStatus`.
   - Extend `InternalJudgeTask` (source code, language metadata/compile command, `judge_mode`/SPJ fields, `remove_end_blank`, enabled testcase file metadata — zero testcase bytes) and `InternalJudgeResult` (per-case `cases: Vec<InternalJudgeCaseResult>`) so stateless `rhenium-judger` consumes the final contract directly.
   - Retire legacy `JudgeTaskMessage` (update `rhenium-judger` reference, remove from OpenAPI and `contracts/ts/JudgeTaskMessage.ts`).
   - Add externalized `SubmissionConfig` (`cooldown_secs = 3`, `max_per_minute = 20`) under `[submission]` in `ApiConfig` / `config/api.example.toml`, atomic Redis submission rate-limit keys/Lua check, and `MqConsumer::next_delivery()` using existing locked `futures-lite`.
2. **`rhenium-submission` Vertical Slices (`submit/`, `query/`, `rejudge/`, `consumer/`, `shared.rs`, `lib.rs`)**:
   - 5 REST operations across 3 narrow `FromRef` factories (`GET /api/submissions` cursor-paginated, `GET /api/submissions/{id}`, `GET /api/submissions/{id}/status`, `POST /api/submissions`, `POST /api/admin/rejudge`).
   - Strict code-share, `open_case_result`, practice/contest isolation, hidden-problem/contest-phase guards, `COALESCE(contest_problem.*, problem.*)` effective limits, queue-publish failure fallback (`SubmittedFailed` + 503), 4-scope audited rejudge with idempotent `COUNT(*) FILTER` statistics recalculation (zero `-1` decrements), and CAS `judge.result` consumer.
3. **`rhenium-api` Assembly & Contract Sync**:
   - Mount all 3 `rhenium-submission` factories, wire `SubmissionConfig` into `AppState`, spawn/gracefully-drain the `judge.result` background consumer, remove `/api/submission/ping` and `JudgeTaskMessage`, and synchronize OpenAPI/TS contracts (97 → 101 operations).

## Impact
- **Zero new external crates** (`futures-lite = "2.6.1"` is already locked in `backend/Cargo.lock`), **zero lateral domain dependencies** on `rhenium-user`, `rhenium-problem`, or `rhenium-contest`, and **zero database migrations** (`0001_init.sql` + `0002_submission_judge_version.sql` already provide all columns including `submission.judge_version`).
- Preserves permanent invariants: no submission deletion, no subtractive `-1` statistics decrements, no testcase file bytes in Redis/MQ, pure `HttpOnly` cookie session auth, and single-file discipline (`<= ~320` lines).
