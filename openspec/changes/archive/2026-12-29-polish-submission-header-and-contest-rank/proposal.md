# Proposal

## Why

1. In the problem detail code submission dialog (`ProblemSubmission.vue`), the header only displays `代码提交` and a bare problem ID tag (`题目 #2522`), forcing users to double-check which problem they are submitting to.
2. The Classic contest scoreboard (`RankingComponent.vue`) has a fixed `1000px` width without frozen identity columns, hardcoded light-mode header styles (`#F8F8F9` and stale `bg-red-400`), oversized `80px` cells, non-clickable problem headers that hide `RankProblemDto.title` and per-problem scored attempt stats, no participant search/filter or optional auto-refresh, and bare error/empty states.
3. The Owner requested confirming and locking down the contest scoreboard tie-breaking rule: when `solved_count` and `total_penalty_mins` are tied, the participant with the earlier last-AC timestamp (`last_ac_at`) MUST rank ahead.

## What Changes

- **Problem submission dialog header**: Extend `ProblemSubmission.vue` to accept optional `title` and `display_id` from `ProblemStatement.vue` and display the problem badge alongside the truncated problem title (with hover tooltip) next to `代码提交` in both practice and contest views.
- **Backend scoreboard tie-break audit & regression lock**: Verify `compute_acm_scoreboard` (`backend/crates/rhenium-contest/src/rank/scoreboard.rs`) and `service.rs` enforce `solved_count DESC, total_penalty_mins ASC, last_ac_at ASC, user_id ASC` with no edge-case regressions, and add dedicated multi-problem, post-AC, and sub-minute tie-break regression tests in `rhenium-contest`. Keep `ContestRankDto` / `RankCellDto` and database schema unchanged (per Owner `e1329` Option A).
- **Classic contest scoreboard frontend upgrade (`RankingComponent.vue`)**:
  - Replace fixed `1000px` width with full-width `w-full` scrollable `DataTable`, freezing the 5 summary columns (`排名`, `用户名`, `姓名`, `总时间`, `AC`) on desktop viewports (`>= 768px`) and unfreezing on narrow viewports (`< 768px`) so mobile users can scroll freely to all problem columns without occlusion.
  - Enhance problem column headers with links to `ContestProblem`, full title tooltips, and full-scoreboard `AC / 计分尝试人数` counters (`is_solved` over `is_solved || wrong_tries > 0`, explicitly excluding non-penalized CE-only attempts per Owner `e1329`).
  - Add real-time username/nickname search and status filters (`全部` / `仅看有 AC` / `仅看有计分记录`, where `仅看有计分记录` matches rows with any problem satisfying `is_solved || wrong_tries > 0`) while preserving original 1-based full-scoreboard ranks and keeping the three manager-only Excel export buttons (`导出已做名单`, `导出未做名单`, `导出全部名单`) directly accessible.
  - Modernize light/dark theme styling, tighten cell height (`~56px`), add high-contrast ACM/ICPC cell & First Blood styling, top-3 medal accents, persistent current-user row highlighting, and `last_ac_at` tie-break tooltips.
  - Add a compact personal rank summary strip (with filter-clearing「定位到我」), `cached_at` last-updated indicator, opt-in「自动刷新」toggle (default off, reset to off on contest switch), pagination `[10, 20, 50, 100]` (default `20`), and proper error/empty states.

## Capabilities

### Modified Capabilities

- `contest-rank-and-clarifications` adds explicit multi-problem `last_ac_at` tie-break scenarios and upgrades Classic contest scoreboard layout, responsive frozen columns, scored-attempt search/filter, column headers, opt-in auto-refresh, and error/empty-state requirements.
- `submission-lifecycle` adds the requirement that `ProblemSubmission.vue` displays the problem title alongside the problem badge in the code submission dialog header.

## Impact

- **Backend (delegated to GPT / Codex `gpt-6.2-sol`)**: Audit `backend/crates/rhenium-contest/src/rank/` and add regression tests in `backend/crates/rhenium-contest/tests/contest_core.rs`. No OpenAPI/TS schema changes and no database migrations.
- **Frontend (implemented directly by Gemini per Owner instruction `76096185`)**: `ProblemSubmission.vue`, `RankingComponent.vue`, and corresponding unit tests (`ProblemSubmission.test.ts`, `RankingComponent.test.ts`, `ContestViews.test.ts`).
