# Tasks

> **Pre-existing worktree baseline**: `Makefile:74` (`dev-api` adding `--bin rhenium-api`) is an owner-approved pre-existing unstaged edit. Preserve it untouched during Block 1 and Block 2; include it in the final owner-approved commit.

## Block 1: Backend APIs, Migration 0007, 5s Coalescing ContestRank & Contract Sync

- [x] 1.1 Add migration `db/migrations/0007_submission_user_problem_idx.sql` (`CREATE INDEX IF NOT EXISTS idx_submission_user_problem_id ON submission (user_id, problem_id, id DESC);`) and register it in integration migration fixtures (`backend/apps/rhenium-api/tests/live_e2e.rs`, `cache_block1/support.rs`, `cache_block3/support.rs`).
- [x] 1.2 Define `ProblemUserStatus` (`AC | WA | TLE | MLE | RE | CE`) with `utoipa::ToSchema` and mapping helpers (`from_problem_submission` with `RE` fallback; `from_contest_submission` returning `None` for non-6 statuses) in `rhenium-core`, and register it in `backend/apps/rhenium-api/src/openapi.rs`.
- [x] 1.3 Update `rhenium-problem` (`dto.rs`, `catalog.rs`) to expose `ce_count` on `ProblemListItemDto` and `ProblemDetailDto` from `problem_statistics`, and overlay per-caller `user_status` outside shared caches on `GET /api/problems` and `GET /api/admin/problems` via a single-snapshot `LEFT JOIN LATERAL (... ORDER BY id DESC LIMIT 1)` across all submissions (`is_solved` AC first, else latest submission mapped with `RE` fallback).
- [x] 1.4 Update `rhenium-submission` (`query/dto.rs`, `query/list.rs`, `query/detail.rs`) to expose `nickname` (`COALESCE(u.nickname, '')`) and `language_name` (`LEFT JOIN language` regardless of `is_enabled`, fallback `language_id::text`) on `SubmissionListItemDto` (shared by `SubmissionDetailDto`).
- [x] 1.5 Update `ContestRank` 5-second coalescing window, unified expiry deadline, and metadata:
  - Change `RedisKey::ContestRank` default TTL in `rhenium-infra/src/cache/keys.rs` (and its unit test) from `15s` to `5s`, and change `rhenium-contest/src/rank/service.rs` TTL from `15_000ms` to `5_000ms`.
  - Add a window-aware versioned loader entrypoint in `rhenium-infra/src/cache/` (`locked_versioned.rs` / `locked.rs`) where `published_at_ms` and `valid_until_ms = published_at_ms + ttl_ms` serve as the single authoritative deadline shared by `ContestRankDto.cache_expires_at`, `CacheEnvelope::decode` hit checks, and Redis `SET ... PX remaining` (releasing lock without publishing if `remaining <= 0` for non-`requires_valid_until` caches, while preserving `AuthzDecision` fail-closed `BoundaryElapsed` semantics).
  - Stop bumping `contest_rank` epoch and invalidating `RedisKey::ContestRank` in `rhenium-submission/src/consumer/handler.rs` for ordinary terminal `judge.result` completions (keep `user_profile` epoch bump and `UserStats`/`UserProfile` invalidation intact; keep explicit admin `rejudge/service.rs`, contest config/lineup/participant mutations, bound-problem title edits in `problem/service.rs:322`, and `sysadmin` membership updates bumping `contest_rank` / `sysadmin_members` atomically).
  - Extend `RankRowDto` with `username` and `nickname` (batch-loaded inside `CachedRank`) and `ContestRankDto` with `cached_at` and `cache_expires_at` (`valid_until_ms` when `v2_read_enabled` is true, else `server_time`).
- [x] 1.6 Update `rhenium-contest` (`problem/dto.rs`, `problem/service.rs`, `contest/dto.rs`, `contest/views.rs`, `contest/catalog.rs`):
  - Overlay per-caller in-window `user_status: Option<ProblemUserStatus>` on `ContestProblemDto` outside `ContestProblemListStatic` in a single SQL snapshot together with `accepted`/`attempted` using per-problem `ORDER BY id DESC LIMIT 1` (preserving `progress`; mapping only after picking the latest row, returning `None` for non-6 statuses).
  - Expose `updated_at: UtcDateTime` from `contest.updated_at` on `ContestListItemDto` (automatically flattened into `ContestOverviewDto` and `AdminContestDetailDto`) and `ContestInfoRow`.
- [x] 1.7 Synchronize OpenAPI and TypeScript contracts via `make sync-contracts` (`contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`) and add/update Rust unit + mandatory live/ignored integration tests:
  - Unit & DB tests covering #1–#9, migration `0007`, disabled-language resolution (`id = 48` / `is_enabled = FALSE`), post-AC scoreboard ignore invariant, earlier-`WA` + latest-`Pending` (`"RE"` in problem catalog, `null` in contest lineup) and earlier-`AC` priority, pre-warmed legacy `CachedRank` / `ContestInfoRow` Redis payload rebuild, and artificially delayed publish deadline boundary (reuse before deadline, no stale hit after deadline, bypass `v2_read_enabled = false` returns `cache_expires_at == server_time`).
  - Update `backend/crates/rhenium-submission/tests/cache_epoch_invalidation.rs`: assert `(user_profile, contest_rank)` epoch sequence `(0,0) -> (1,0) [terminal] -> (1,0) [duplicate] -> (2,1) [rejudge] -> (2,1) [stale callback] -> (3,1) [post-rejudge terminal]`, and change the `:213` fault-injection check constraint to `CHECK (scope <> 'contest_rank' OR version < 2)` verifying full rejudge transaction rollback leaving `(3,1)` intact.
  - Add isolated dual-process 200-concurrency acceptance fixture (`-- --ignored`): two `rhenium-api` processes serving the same contest with 200 concurrent rank requests interleaved with ordinary terminal judge completions, asserting actual `business_loader_calls == 1` within the 5s window, `business_loader_calls == 2` with the new result after expiry, and immediate recomputation without waiting for TTL upon admin invalidation (rejudge / contest metadata edit).

### Block 1 Mandatory Verification Commands

> All commands below are **mandatory acceptance gates**. If isolated PostgreSQL, Redis, or RabbitMQ infrastructure is unavailable, record those ignored suites explicitly as **UNVERIFIED**—never mark Block 1 passed without running them.

- `make fmt-check`
- `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`
- `cargo test --manifest-path backend/Cargo.toml --workspace --locked`
- `make verify-contracts`
- Build API binary for live fixtures: `cargo build --manifest-path backend/Cargo.toml -p rhenium-api --bin rhenium-api --locked`
- Consumer/rejudge epoch coalescing & rollback acceptance (isolated PG + Redis + RabbitMQ):
  `cargo test --manifest-path backend/Cargo.toml -p rhenium-submission --test cache_epoch_invalidation --locked -- --ignored --nocapture`
- Dual-process 200-concurrency 5s window, delayed-publish boundary, legacy payload rebuild & Block 1 API acceptance (isolated PG + Redis):
  `cargo test --manifest-path backend/Cargo.toml -p rhenium-api --test <block1_acceptance_target> --locked -- --ignored --nocapture` (replace `<block1_acceptance_target>` with the exact integration test target added in 1.7)

## Block 2: Classic Frontend UI Updates & Verification

- [x] 2.1 Add shared Classic attempt-status Tag helper (`frontend/src/themes/classic/shared/attemptStatus.ts`) mapping `ProblemUserStatus` (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow) for reuse across problem list and contest problem list.
- [x] 2.2 Update `frontend/src/themes/classic/pages/problems/ProblemsPage.vue`:
  - Render `user_status` using the shared 6-color Tag helper (omit when `null`/`undefined`).
  - Include `CE` in the 6-verdict progress bar list (default neutral track, yellow filled bar), format all percentages uniformly to 2 decimals (`0.00%`), keep fill widths strictly proportional, center labels inside normal-width filled bars (`pct >= 20`), and render an independent centered track text layer for zero/narrow bars (`pct < 20`) so `0/0`, `0/10`, `1/80`, and `100.00%` are all legible without `NaN` or bar distortion.
- [x] 2.3 Update `frontend/src/themes/classic/pages/submissions/StatusIndex.vue` and `StatusDetail.vue`:
  - Render `nickname || username` in the `StatusIndex.vue` user column.
  - Prefer `submission.language_name` over client-side `languageName(submission.language_id)` in both list and detail views.
- [x] 2.4 Update `frontend/src/themes/classic/pages/contests/RankingComponent.vue`, `ProblemsComponent.vue`, and `homeworkDetail.vue`:
  - `RankingComponent.vue`: show `username` in "用户名" and `nickname` in "姓名"; compute server-clock-anchored refresh countdown from `cache_expires_at - server_time` (degrading safely to `0` without `NaN` or permanent disable when timestamps are missing/invalid), disable refresh with `"数据更新倒计时: N秒"` until `0`, enable with `"可获取最新数据"` at `0`, and clear timers on unmount/contest switch.
  - `ProblemsComponent.vue`: render `user_status` using the shared 6-color Tag helper (omit when empty).
  - `homeworkDetail.vue`: format and display `homework.updated_at` in "最近更新".
- [x] 2.5 Add/update Vitest unit tests covering:
  - Shared attempt-status Tag mapping (`AC/WA/TLE/MLE/RE/CE` and `null`).
  - `ProblemsPage.vue` 6-bar rendering (`CE` yellow fill) and readable percentages at `0/0` (`0.00%`), `0/10` (`0.00%`), `1/80` (`1.25%`), and full (`100.00%`) without `NaN` or distorted fill ratio.
  - `StatusIndex.vue` nickname/fallback & disabled historical language (`language_id = 48`, `language_name`) rendering, plus `StatusDetail.vue` disabled historical language `language_name` rendering.
  - `RankingComponent.vue` username/nickname columns, countdown gating (`"数据更新倒计时: N秒"` -> `"可获取最新数据"`), missing/invalid timestamp fallback (no `NaN`, button enabled), and timer cleanup on unmount.
  - `ProblemsComponent.vue` 6-color status Tag rendering and `homeworkDetail.vue` `updated_at` formatting.

### Block 2 Mandatory Verification Commands

- `make verify-contracts`
- `cd frontend && pnpm run check`
- `cd frontend && pnpm run test`
- `cd frontend && pnpm run build`
- `make openspec-check`

### Known Baseline Debt

- Existing Playwright E2E suite (`frontend/e2e/classic.spec.ts`) has pre-existing anonymous-route login-wall mock debt tracked outside this change and is out of scope here.
- `Makefile:74` pre-existing unstaged edit is preserved untouched during Block 1 and Block 2 and staged only at final owner-approved commit.
