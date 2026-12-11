# Design: `rhenium-submission` Core Domain & `judge.result` Consumer

## 1. Module Architecture & Dependencies

- **Vertical slices under `backend/crates/rhenium-submission/src/`** (single file `<= ~320` lines; zero dependency on `rhenium-user`, `rhenium-problem`, or `rhenium-contest`; drop `ts-rs`):
  - `lib.rs`: 3 narrow `FromRef` route factories (`submission_optional_routes`, `submission_authenticated_routes`, `admin_routes`) + `spawn_judge_result_consumer(...)` entry point for `apps/rhenium-api`.
  - `shared.rs`: pure access/visibility helpers (`ContestPhase`, `ContestStaffRole`, `check_contest_access`, `resolve_detail_visibility`, `record_admin_operation`).
  - `submit/{mod.rs, dto.rs, service.rs}`: code validation, per-user rate limit, practice/contest admission & language intersection, effective limit resolution (`COALESCE(cp.*, p.*)`), transactional insert, Redis `JudgePendingQueue` + `JudgeStatusCache` update, RabbitMQ `judge.task` publish with `SubmittedFailed` fallback.
  - `query/{mod.rs, dto.rs, list.rs, detail.rs}`: cursor-paginated list (`CursorPageData`), submission detail with `code_share`/`open_case_result`/`error_message` gating, and lightweight status polling (`queue_ahead` from `pending_queue_ahead`, no code/diagnostics).
  - `rejudge/{mod.rs, dto.rs, service.rs, recalc.rs}`: 4-scope admin rejudge (`submission | problem | contest | contest_problem`), batch cap (`<= 5000`), resource ownership guard, transactional reset + `judge_version + 1` + `submission_case` clear + idempotent `COUNT(*) FILTER` recalculation of `problem_statistics`, `user_solved_problem`, and `user_statistics`, `operation_log`, cache invalidation, and task re-dispatch.
  - `consumer/{mod.rs, handler.rs, stats.rs}`: `judge.result` manual-ack loop with graceful shutdown, stale/duplicate suppression, monotonic intermediate CAS updates, single-transaction terminal CAS (`WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7)`), `submission_case` upsert, atomic statistics update, post-commit cache invalidation, and `SystemErrorLogger` reporting.
- **No database schema changes**: reuses `submission` (+ `0002_submission_judge_version.sql` `judge_version BIGINT NOT NULL DEFAULT 1`), `submission_case`, `problem_statistics`, `user_solved_problem`, `user_statistics`, `operation_log`, and read-only joins on `problem`, `problem_case`, `problem_language`, `language`, `contest`, `contest_problem`, `contest_language`, `contest_user`, `contest_collaborator`, `user_account`.

## 2. Core Technical Decisions

### D1. Shared Primitives, Wire Contracts & Configuration
- **`rhenium-core/src/judge.rs`**:
  - Add `utoipa::ToSchema` on `JudgeStatus` serialized as integer `i16` (`#[schema(value_type = i16)]`) so HTTP DTOs expose integer status codes matching the existing `Serialize`/`Deserialize` implementation.
  - Remove legacy `JudgeTaskMessage` (update `apps/rhenium-judger/src/main.rs` to validate `InternalJudgeTask`, remove from `rhenium-api/src/openapi.rs`, and delete `contracts/ts/JudgeTaskMessage.ts` via `make sync-contracts`).
  - Extend `InternalJudgeTask` (internal MQ payload, never schema-exported):
    - `submit_id`, `problem_id`, `contest_id`, `problem_judge_version`, `submission_judge_version`, `time_limit_ms`, `memory_limit_mb`, `stack_limit_mb`
    - `language_id: i64`, `language_name: String`, `compile_command: Option<String>`
    - `judge_mode: String`, `remove_end_blank: bool`, `spj_code: Option<String>`, `spj_language: Option<String>`
    - `code: String`
    - `cases: Vec<InternalJudgeCaseSpec>` (`case_id: i64`, `seq: i32`, `input_file: String`, `output_file: String` — file names/metadata only, zero testcase bytes).
  - Extend `InternalJudgeResult` (internal MQ payload, never schema-exported) with `#[serde(default)] pub cases: Vec<InternalJudgeCaseResult>` (`case_id: i64`, `seq: i32`, `status: JudgeStatus`, `time_ms: i32`, `memory_kb: i32`, `checker_message: Option<String>`).
- **`rhenium-infra`**:
  - `config.rs` & `config/api.example.toml`: Add `SubmissionConfig { pub cooldown_secs: u64, pub max_per_minute: u64 }` under `[submission]` (`default: cooldown_secs = 3, max_per_minute = 20`; env `SUBMISSION_COOLDOWN_SECS` and `SUBMISSION_MAX_PER_MINUTE`; reject `max_per_minute == 0 || max_per_minute > 10_000 || cooldown_secs > 3_600`). `JudgerConfig` rejects `[submission]`.
  - `cache/keys.rs` & `cache/client.rs`: Add `RedisKey::SubmissionCooldown(UserId)` (`rhenium:submission:cooldown:{uid}`) and `RedisKey::SubmissionMinuteWindow(UserId)` (`rhenium:submission:rate_min:{uid}`) + atomic Lua `CacheClient::check_submission_rate_limit(uid, cooldown_secs, max_per_minute) -> AppResult<bool>` (sets cooldown & increments minute counter ONLY when both checks pass).
  - `mq.rs`: Expose `MqConsumer::next_delivery(&mut self) -> Option<AppResult<lapin::message::Delivery>>` backed by existing locked `futures-lite = "2.6.1"` in workspace `Cargo.toml` & `rhenium-infra/Cargo.toml` (zero new crate downloads).

### D2. Submission Validation, Rate Limiting & Queue Dispatch (`submit/`)
- **Validation**:
  - `code`: trimmed non-empty, no NUL byte (`\0`); UTF-8 byte length `1..=65_536` (`> 65_536` -> `400 SubmissionCodeTooLong`, empty/NUL -> `400 ValidationFailed`).
  - Rate limit: skipped for `sysadmin`; otherwise calls `check_submission_rate_limit(actor.user_id, config.cooldown_secs, config.max_per_minute)` -> `429 RateLimitExceeded` when denied.
- **Access & Language Checks**:
  - **Practice (`contest_id == None`)**: problem must exist (`404 ProblemNotFound`); if `problem.visibility == 2` and caller lacks `problem:view:all` -> `403 ProblemHidden`; language must exist in `problem_language` with `language.is_enabled = TRUE` (`400 SubmissionLanguageUnsupported`).
  - **Contest (`contest_id == Some(cid)`)**: load contest + enrollment + collaborator; hidden contest to non-staff -> `404 ContestNotFound`; staff (`FullManage | Collaborator | sysadmin`) may submit in `upcoming` or `running` without `contest_user` row (ended -> `403 ContestEnded`); non-staff must be enrolled (`403 ContestAccessDenied`) and in `running` phase (`upcoming` -> `403 ContestNotStarted`, `ended` -> `403 ContestEnded`). Problem must be bound in `contest_problem` (`404 ProblemNotFound`); language must be in `problem_language ∩ contest_language` with `language.is_enabled = TRUE` (`400 SubmissionLanguageUnsupported`).
  - **Enabled testcases**: load enabled `problem_case` rows (`is_enabled = TRUE ORDER BY sort_order ASC, id ASC`); if empty -> `404 ProblemTestcaseMissing`.
  - **Effective limits**: `COALESCE(cp.time_limit_ms, p.time_limit_ms)` (and memory/stack).
- **Commit & Dispatch Ordering (per `judge-cache-queue` & `judge-messaging`)**:
  1. Insert `submission` (`status = Pending (5)`, `judge_version = 1`, `code_bytes`, `client_ip`) and `COMMIT`.
  2. Call `cache.enqueue_pending_submission(submit_id)` and write initial `Pending` `JudgeStatusCache` via `cache.upsert_submission_status_cas(...)`.
  3. Call `mq.publish_json(topology::JUDGE_TASK_QUEUE, &task)` (with broker publisher confirmation).
  4. **Failure fallback**: if step 2 or step 3 fails, CAS-update `submission` to `SubmittedFailed (10)` (`WHERE id = $1 AND judge_version = 1 AND status = 5`), best-effort `remove_pending_submission`, record `SystemErrorRecord(ErrorService::Api, ...)`, and return `503 ServiceUnavailable`.

### D3. Visibility, Cursor Listing & Status Polling (`query/`)
- **`GET /api/submissions` (`optional_auth`)**:
  - Cursor pagination via `CursorPageQuery` (`cursor: Option<i64>`, `size: u32` `10..=50`, default `20`), ordered `s.id DESC` with `WHERE ($cursor IS NULL OR s.id < $cursor)` and `LIMIT size + 1`.
  - Filters: `problem_id`, `contest_id`, `user_id`, `mine: Option<bool>` (`mine = true` without session -> `401 AuthUnauthorized`, overrides `user_id`), `language_id`, `status: Option<JudgeStatus>`.
  - Visibility scoping:
    - When `contest_id == None` and caller lacks `submission:view:all`: force `s.contest_id IS NULL AND p.visibility = 1` (never leaks contest or hidden-problem submissions).
    - When `contest_id == Some(cid)`: enforce End-User Contest Content Guard (unless caller holds `submission:view:all`).
  - List items (`SubmissionListItemDto`) NEVER contain `code` or `error_message`.
- **`GET /api/submissions/{id}` (`optional_auth`)**:
  - Underlying access check: if submission belongs to a contest, non-staff callers lacking `submission:view:all` must pass End-User Contest Content Guard (hidden contest -> `404 ContestNotFound`, non-staff upcoming -> `403 ContestNotStarted`, uninvited/unjoined non-ended-public -> `401`/`403`); if practice submission on hidden problem (`visibility == 2`), callers who are neither author nor holding `problem:view:all` nor `submission:view:all` receive `403 ProblemHidden`.
  - Field-level gating (`resolve_detail_visibility`):
    - `effective_code_share = contest.code_share` (when `contest_id.is_some()`) else `problem.code_share`.
    - `effective_open_case = contest.open_case_result` (when `contest_id.is_some()`) else `problem.open_case_result`.
    - `can_view_code = is_author || has_view_all || effective_code_share`.
    - `can_view_cases = has_view_all || effective_open_case` (author does NOT bypass `open_case_result == false`).
    - `can_view_error = is_author || has_view_all`.
    - Omit (`None`) `code`, `cases`, `error_message` whenever their respective gate is `false`.
- **`GET /api/submissions/{id}/status` (`optional_auth`)**:
  - Enforces the same underlying access check as detail. Reads `cache.get_submission_status(id)` (falling back to lightweight DB projection when absent) and queries `cache.pending_queue_ahead(id)` when `status == Pending`. Returns `SubmissionStatusDto` (status, progress counts, time/memory, judger_node, `queue_ahead`, `updated_at`) without code or error text.

### D4. Audited Rejudge & Idempotent Statistics Recalculation (`rejudge/`)
- **`POST /api/admin/rejudge`**: route-level `require_permission_middleware(perm::JUDGE_REJUDGE)`.
- **Scopes** (`RejudgeScope`): `submission` (`submit_id`), `problem` (`problem_id`, optional `include_contest: bool = false`), `contest` (`contest_id`), `contest_problem` (`contest_id` + `problem_id`). Batch cap `MAX_REJUDGE_BATCH = 5000` (`400 ValidationFailed` if exceeded; `404 SubmissionNotFound` if 0 matched).
- **Resource ownership guard** (for callers lacking `:all` overrides):
  - `problem`: requires `problem:update:all` OR (`problem.created_by == actor.user_id && problem:update`); `include_contest = true` additionally requires `contest:update:all`.
  - `contest` / `contest_problem`: requires contest `FullManage` (`contest:update:all` OR `contest.creator_id == actor.user_id && contest:update`); `contest_problem` additionally verifies `(contest_id, problem_id)` exists in `contest_problem` (`404 ProblemNotFound`).
  - `submission`: enforces per-domain ownership (`contest_id = Some(cid)` requires contest `FullManage`; `contest_id = None` requires problem management `problem:update:all` OR `problem.created_by == actor.user_id && problem:update`).
- **Transactional Reset + Idempotent Recalculation (ZERO `-1` decrements)**:
  - Lock matching `submission` rows (`ORDER BY id ASC FOR UPDATE`), verify enabled `problem_case` rows exist for each affected problem (`404 ProblemTestcaseMissing`), reset `status = 5, judge_version = judge_version + 1, time_ms = 0, memory_kb = 0, error_message = NULL, judger_node = NULL`, `DELETE FROM submission_case WHERE submission_id = ANY($ids)`.
  - In the SAME transaction, recompute affected rows from `submission` fact table using `COUNT(*) FILTER (WHERE status = ...)` (counting judged terminal statuses `status NOT IN (5, 6, 7, 10)`, excluding intermediate states and `SubmittedFailed`):
    - `problem_statistics` for all affected `problem_id`s;
    - `user_solved_problem` for all affected `(user_id, problem_id)` pairs (`is_solved = BOOL_OR(status = 0)`, first AC `submission_id` & `solved_at` ordered by `created_at ASC, id ASC`, or `FALSE / NULL` if no terminal AC remains);
    - `user_statistics` for all affected `user_id`s (recomputing `submission_count`, `ac_count`, `solved_count`, `last_solved_at` from `submission` + `user_solved_problem`).
  - Record `operation_log` (`op_type = "REJUDGE"`), `COMMIT`.
- **Post-Commit**: invalidate `UserStats(uid)` + `UserProfile(uid)` for affected users and `ContestRank(cid)` for affected contests; re-enqueue `JudgePendingQueue`, upsert `Pending` `JudgeStatusCache`, and publish `InternalJudgeTask` to `judge.task` (per-item dispatch failure CAS-marks `SubmittedFailed (10)` with matching new `judge_version`, removes from pending queue, records `SystemErrorLogger(Api)`, and reports `failed_count`).

### D5. `judge.result` Consumer & Graceful Shutdown (`consumer/` + `apps/rhenium-api`)
- Spawned in `rhenium-api/src/main.rs` after dependency assembly; listens on `topology::JUDGE_RESULT_QUEUE` with manual ack and a `tokio::sync::watch` shutdown signal drained before `error_log_worker.shutdown(...)` and `pool.close()`.
- **Pure decision seam + transactional handler**:
  - Malformed JSON or unknown `submit_id` -> `reject(requeue = false)` (routes to `judge.result.dlq`) + `SystemErrorLogger(Api)`.
  - Stale `submission_judge_version` (`!= current.judge_version`) or already terminal (`!current.status.is_intermediate()`) -> idempotent ignore + `ack`.
  - `Started` / `Progress` (intermediate `Compiling | Judging`): monotonic CAS `UPDATE submission ... WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7)` + `cache.upsert_submission_status_cas(...)` + `ack`.
  - `Finished` (terminal status): single PG transaction:
    1. CAS claim `UPDATE submission SET status=$2, time_ms=$3, memory_kb=$4, error_message=$5, judger_node=$6 WHERE id=$1 AND judge_version=$7 AND status IN (5, 6, 7) RETURNING user_id, problem_id, contest_id, created_at` (0 rows -> commit & `ack`).
    2. Upsert `result.cases` into `submission_case` (`ON CONFLICT (submission_id, case_id) DO UPDATE`).
    3. Atomic `INSERT ... ON CONFLICT DO UPDATE` on `problem_statistics` (bucketed by `JudgeStatus`).
    4. Atomic upsert on `user_solved_problem` (detecting first transition to `is_solved = TRUE`) and `user_statistics` (contest AC included; `solved_count + 1` only on first AC).
    5. `COMMIT`.
    6. Post-commit best-effort: `remove_pending_submission`, terminal `upsert_submission_status_cas`, `invalidate_many(&[UserStats(uid), UserProfile(uid), ...ContestRank(cid)])`; if `status == SystemError`, record `SystemErrorRecord(ErrorService::Judger, ...)`; then `ack`.
  - Transient DB failure -> log warning, short backoff, `reject(requeue = true)`.

### D6. Endpoint Inventory (5 REST Operations; Total 97 - 1 + 5 = 101)
| # | Tier | Method | Path | Guard |
| --- | --- | --- | --- | --- |
| 1 | optional_auth | GET | `/api/submissions` | `OptionalUser` (practice-only for non-`submission:view:all` when `contest_id` absent; Content Guard when `contest_id` set; `?mine=true` requires auth) |
| 2 | optional_auth | GET | `/api/submissions/{id}` | `OptionalUser` (problem/contest access + `code_share` + `open_case_result` + author/`submission:view:all` gating) |
| 3 | optional_auth | GET | `/api/submissions/{id}/status` | `OptionalUser` (same access check; lightweight status + `queue_ahead`, no code/diagnostics) |
| 4 | authenticated | POST | `/api/submissions` | `CurrentUser` (rate limit, code bounds, problem/contest access, language intersection, enabled testcases) |
| 5 | authenticated | POST | `/api/admin/rejudge` | `judge:rejudge` + scope ownership guard + `operation_log` |

## 3. Pre-Agreed Testing Seams (Option A Layout)

- **Inline unit tests (`<= 150` lines)**:
  - `rhenium-core/src/judge.rs`: `JudgeStatus` integer round-trip + OpenAPI schema check, extended `InternalJudgeTask` & `InternalJudgeResult` (with `cases`) JSON round-trip and backwards-default empty `cases`.
  - `rhenium-infra/src/config.rs` / `config_tests.rs`: `[submission]` TOML + `SUBMISSION_COOLDOWN_SECS`/`SUBMISSION_MAX_PER_MINUTE` precedence, validation bounds, and `JudgerConfig` rejecting `[submission]`.
  - `rhenium-infra/src/cache/keys.rs`: `SubmissionCooldown` & `SubmissionMinuteWindow` key formatting and non-lock classification.
- **Black-box & pure-logic tests (`backend/crates/rhenium-submission/tests/submission_core.rs`)**:
  - Code validation (`0`, whitespace, NUL, `1`, `65_536`, `65_537 -> SubmissionCodeTooLong`).
  - Practice vs contest admission matrix (hidden problem, upcoming/running/ended, non-enrolled vs staff testing, language intersection).
  - Detail visibility matrix (`code_share` contest override, `open_case_result == false` hiding cases even from author, `submission:view:all` override, `error_message` visibility).
  - Pure `judge.result` consumer transition/CAS & statistics bucket classifier + DLQ vs requeue vs ack decision tests.
  - Real-factory Axum `oneshot` router tests on `rhenium-submission` factories (`POST /api/submissions` anonymous 401, `POST /api/admin/rejudge` lacking `judge:rejudge` 403 before DB extraction, `GET /api/submissions?mine=true` anonymous 401).
- **API Assembly & OpenAPI Parity (`backend/apps/rhenium-api/src/router_tests.rs` & `openapi.rs`)**:
  - Mount all 3 real `rhenium-submission` route factories; verify anonymous 401 on `POST /api/submissions` & `POST /api/admin/rejudge`, `user`/`collaborator` 403 `PERM_FORBIDDEN` (`pool_extractions == 0`) on `POST /api/admin/rejudge`, removal of `/api/submission/ping` and `JudgeTaskMessage`, 101 operations, 0 dangling `$ref`, 0 untyped `Value`.
