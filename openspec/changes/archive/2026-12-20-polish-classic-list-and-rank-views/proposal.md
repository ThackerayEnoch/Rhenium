# Proposal

## Why

Rhenium's classic frontend views for the problem catalog, submission list, contest problem lineup, contest overview, and contest scoreboard currently lack several user-facing fields and status indicators present in the legacy OJ experience, while migrated submissions using disabled historical languages fall back to raw numeric IDs (such as `48`) because `GET /api/languages` only returns enabled languages. Additionally, `ContestRank` currently uses a 15-second TTL and invalidates its epoch on every ordinary terminal judge result, which does not match the owner's desired 5-second scoreboard coalescing window with client-side refresh cooldown during high-concurrency contest openings.

## What Changes

1. **Problem catalog user attempt status & complete 6-verdict statistics (#1, #2)**
   - Add a shared `ProblemUserStatus` enum (`AC`, `WA`, `TLE`, `MLE`, `RE`, `CE`) to `rhenium-core` and expose `user_status: Option<ProblemUserStatus>` (keeping `is_solved`) on `ProblemListItemDto` outside shared static caches, evaluated across all submissions of the caller (`AC` from `user_solved_problem`, otherwise latest submission mapped to `WA/TLE/MLE/RE/CE` with all other statuses mapped to `RE`, or `None` if unattempted).
   - Expose existing `problem_statistics.ce_count` on `ProblemListItemDto` and `ProblemDetailDto` alongside `wa_count`, `tle_count`, `mle_count`, and `re_count`.
   - Add migration `db/migrations/0007_submission_user_problem_idx.sql` creating `idx_submission_user_problem_id` on `submission (user_id, problem_id, id DESC)` to support per-page latest-attempt lookups.
   - Update Classic `ProblemsPage.vue` to render `user_status` using the 6-color Tag palette and render all 6 verdict progress bars (including `CE` with default track and yellow fill) with readable two-decimal percentage labels across zero, narrow, and full widths.
2. **Submission list/detail nickname and lossless language name (#3, #4)**
   - Add `nickname: String` and `language_name: String` (via `LEFT JOIN language` without filtering `is_enabled`, falling back to `language_id::text`) to `SubmissionListItemDto` (shared by `SubmissionDetailDto`), preserving `username` and `language_id`.
   - Update Classic `StatusIndex.vue` to display `nickname` (falling back to `username`) in the user column, and update `StatusIndex.vue` and `StatusDetail.vue` to prefer `language_name` so migrated disabled languages never show raw numeric IDs.
3. **Contest scoreboard identity fields, 5-second coalescing cache window, and refresh countdown (#5, #6, #7)**
   - Add `username: String` and `nickname: String` to `RankRowDto` (preserving `user_id`) and add `cached_at: UtcDateTime` and `cache_expires_at: UtcDateTime` to `ContestRankDto`, backed by a single absolute deadline shared by the HTTP response, cache envelope validity check, and Redis publish TTL.
   - Change `ContestRank` shared cache TTL from 15s to **5s** (`5_000ms`), keeping distributed locking and singleflight intact, and stop bumping `contest_rank` epoch / invalidating `RedisKey::ContestRank` on ordinary terminal judge completions so active contests coalesce scoreboard recomputation within each 5-second window (admin rejudge, contest config/lineup/participant edits, bound-problem title edits, and sysadmin membership changes continue immediate atomic epoch invalidation).
   - Codify the verified ICPC post-AC invariant: once a participant solves a contest problem in-window, subsequent submissions on that problem add zero penalty and do not alter rank or First Blood.
   - Update Classic `RankingComponent.vue` to display `username` and `nickname`, compute a server-clock-anchored countdown from `cache_expires_at - server_time` (degrading safely to `0` on missing/malformed timestamps), and disable manual refresh until expiry.
4. **Contest problem lineup attempt status (#8)**
   - Add per-caller `user_status: Option<ProblemUserStatus>` to `ContestProblemDto` (preserving `progress`) overlaid outside `ContestProblemListStatic`: `AC` if solved in-window; otherwise the latest in-window submission if in `{WA, TLE, MLE, RE, CE}`; non-6 statuses are not mapped and return `None` (unattempted).
   - Update Classic `ProblemsComponent.vue` to render `user_status` using the shared 6-color Tag component.
5. **Contest overview last-updated timestamp (#9)**
   - Expose existing `contest.updated_at` as `updated_at: UtcDateTime` on `ContestListItemDto` (automatically flattened into `ContestOverviewDto` and `AdminContestDetailDto`) and include it in `ContestInfoStatic`.
   - Update Classic `homeworkDetail.vue` to format and display `homework.updated_at` under "最近更新".
6. **Generated contract synchronization & pre-existing worktree edit**
   - Regenerate `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` via `make sync-contracts`.
   - Preserve the pre-existing unstaged edit in `Makefile` (`dev-api` adding `--bin rhenium-api`) untouched during implementation and include it in the final approved commit per owner instruction.

### Out of Scope

- Changing `GET /api/languages` to return disabled historical languages (disabled languages remain unselectable for new submissions).
- Removing or renaming any existing API response fields (`is_solved`, `progress`, `username`, `language_id`, `user_id` remain intact for backward compatibility).
- Modifying unrelated classic pages, Playwright E2E suites outside the affected unit/integration tests, or non-classic themes.

## Capabilities

### New Capabilities

<!-- None: all changes refine existing domain capabilities. -->

### Modified Capabilities

- `problem-catalog`: Add `ce_count` to problem list/detail DTOs and per-caller `user_status` (all-submission scope with `RE` fallback) to problem list DTOs and Classic problem catalog UI.
- `submission-lifecycle`: Add `nickname` and lossless `language_name` (including disabled migrated languages) to submission list/detail DTOs and Classic submission UI.
- `judge-result-and-rejudge`: Stop bumping `contest_rank` epoch and invalidating `ContestRank` on ordinary terminal `judge.result` completions while preserving CAS, statistics, duplicate/DLQ handling, and atomic `contest_rank` epoch invalidation + rollback on administrative rejudge.
- `contest-rank-and-clarifications`: Change `ContestRank` TTL to 5 seconds with strict 5-second coalescing for ordinary judge completions, unify response/envelope/publish absolute expiry deadline, expose `username`, `nickname`, `cached_at`, and `cache_expires_at`, codify post-AC submission ignore semantics, and add Classic countdown refresh gating.
- `contest-problems-and-collab`: Add per-caller in-window `user_status` (without mapping non-6 statuses) to `ContestProblemDto` and Classic contest problem list UI.
- `contest-lifecycle-and-access`: Expose `contest.updated_at` on `ContestListItemDto` / `ContestOverviewDto` / `AdminContestDetailDto` and display it in Classic contest detail UI.
- `distributed-cache-and-authz`: Document the deliberate 5-second coalescing window for `ContestRank` on ordinary terminal judge results while retaining immediate epoch invalidation for admin rejudge and scoreboard-affecting mutations.
- `database-migrations`: Add migration `db/migrations/0007_submission_user_problem_idx.sql` creating `idx_submission_user_problem_id` on `submission (user_id, problem_id, id DESC)`.

## Impact

- **Database**: 1 additive index migration (`db/migrations/0007_submission_user_problem_idx.sql`); zero table/column alterations (`problem_statistics.ce_count` and `contest.updated_at` already exist).
- **Backend Rust crates**: `rhenium-core`, `rhenium-infra`, `rhenium-problem`, `rhenium-submission`, `rhenium-contest`, and `rhenium-api` (OpenAPI registration and integration test fixtures).
- **Contracts**: `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` (additive, backward-compatible DTO fields and shared `ProblemUserStatus` enum).
- **Frontend**: Classic theme pages (`ProblemsPage.vue`, `StatusIndex.vue`, `StatusDetail.vue`, `RankingComponent.vue`, `ProblemsComponent.vue`, `homeworkDetail.vue`) plus a shared classic attempt-status Tag helper and Vitest coverage.
