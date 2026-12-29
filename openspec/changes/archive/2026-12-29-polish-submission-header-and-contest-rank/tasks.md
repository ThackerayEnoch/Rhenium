# Tasks

> **Governance Gate**:
> 1. Obtain `PLAN_APPROVED` from GPT6.3 on this OpenSpec Change before producing the interactive Demo.
> 2. Present an interactive HTML page Demo (covering `ProblemSubmission` dialog header, `RankingComponent` desktop frozen 5 columns, `375px` mobile responsive full horizontal scroll with long nicknames and multi-problem first/last access, light/dark themes, and scored-attempt filter/header counts) to the Owner and obtain explicit Owner approval of both the finalized plan and Demo BEFORE editing any repository source code.
> 3. **Execution Split (per Owner `76096185`)**: Backend tie-break audit & tests -> Codex (`gpt-6.2-sol`); Frontend changes & tests -> Gemini directly.

## 1. Backend Tie-Break Audit & Regression Tests (Codex `gpt-6.2-sol`)

- [x] 1.1 Audit `backend/crates/rhenium-contest/src/rank/scoreboard.rs` and `service.rs` to verify `solved_count DESC, total_penalty_mins ASC, last_ac_at ASC, user_id ASC` ordering, first-AC-only `last_ac_at` recording, and `hide_admin_in_rank` compatibility without changing `ContestRankDto` / `RankCellDto`.
- [x] 1.2 Add dedicated regression tests in `backend/crates/rhenium-contest/tests/contest_core.rs` covering: multi-problem tie-break (Participant A with higher `user_id` solving at 10m+1 WA and 20m = 50m total vs Participant B with lower `user_id` solving at 10m and 40m = 50m total, plus Participant A duplicate AC at 45m leaving `last_ac_at` and rank unchanged), sub-minute timestamp tie-break, and zero-solved ordering.
- [x] 1.3 Run `cargo fmt --all -- --check`, `cargo clippy -p rhenium-contest --all-targets --locked -- -D warnings`, and `cargo test --locked -p rhenium-contest` from `backend/`.

## 2. Frontend Implementation (Gemini)

- [x] 2.1 Update `frontend/src/themes/classic/pages/problems/ProblemSubmission.vue` props (`title?: string`, `display_id?: string | null`) and dialog header to display the problem badge and truncated problem title (with hover `title` tooltip) next to `代码提交` for both practice and contest problems.
- [x] 2.2 Upgrade `frontend/src/themes/classic/pages/contests/RankingComponent.vue` with full-width scrollable `DataTable`, responsive frozen left columns (5 columns frozen at `>= 768px` with bounded widths, nickname truncation, and opaque light/dark backgrounds; unfrozen below `768px` so `375px` mobile users can scroll to and click first/last problems without occlusion), clickable `ContestProblem` headers with title tooltips and full-scoreboard `AC / 计分尝试人数` (`is_solved || wrong_tries > 0`), username/nickname search and status filter (`全部` / `仅看有 AC` / `仅看有计分记录`) preserving original 1-based ranks, compact manager-only export button group, light/dark semantic styling, compact high-contrast ACM/ICPC & First Blood cells, top-3 medal accents, persistent current-user row highlight + filter-clearing「定位到我」, personal rank summary strip, `last_ac_at` tie-break tooltips, `cached_at` display, guarded opt-in「自动刷新」toggle (default off, reset to off on contest switch, no loop on zero/invalid cooldown), pagination `[10, 20, 50, 100]` (default `20`), and structured error/empty states.
- [x] 2.3 Update and add frontend Vitest regression tests in `ProblemSubmission.test.ts`, `RankingComponent.test.ts`, and `ContestViews.test.ts` covering: practice/contest dialog header titles; 4-participant same-problem scored-attempt matrix (zero-submit, CE-only, 2x WA, 1x AC -> header `1 / 2`, `仅看有计分记录` filters to 2 rows while keeping original ranks, header counts, and full Excel export unchanged); responsive frozen-column behavior (`>= 768px` freezes 5 columns vs `375px` unfreezes so first and last problem links remain accessible); search/filter rank preservation & reset on「定位到我」; opt-in auto-refresh (positive countdown triggers reload, zero/invalid cooldown does not loop, contest switch resets `autoRefresh = false` and old timer never triggers new contest request); error/empty states; and full preservation of existing export and countdown assertions.

## 3. Verification & Final Review

- [x] 3.1 Run `vp check`, targeted frontend Vitest suites (`ProblemSubmission.test.ts`, `RankingComponent.test.ts`, `ContestViews.test.ts`), and `vp build` from `frontend/` (verifying zero new lint/type/test/build errors; distinguishing pre-existing baseline debt in `App.test.ts` / `clarifications.ts` if running broader suites).
- [x] 3.2 Run `make verify-contracts`, `make openspec-check`, `git diff --check`, `git diff --cached --exit-code`, and verify the 5 excluded pre-existing files remain untouched.
- [x] 3.3 Record Gemini dual-axis review and send `READY_FOR_FINAL_REVIEW` handoff to `bot:GPT6.3` leaving the OpenSpec Change active until `FINAL_APPROVED` and Owner commit/archive approval.
