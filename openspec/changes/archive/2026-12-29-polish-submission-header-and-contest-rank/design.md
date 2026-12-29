# Design

## Context

- `ProblemStatement.vue` already passes the full `problem` object (containing `id`, `title`, and optional `display_id`, where `ContestProblemPage.vue` sets `display_id: sequenceLabel(item.display_seq)`) to `ProblemSubmission.vue`. However, `ProblemSubmission.vue` only narrows its prop type to `{ id, languages }` and renders `题目 #${problem.id}`.
- `backend/crates/rhenium-contest/src/rank/scoreboard.rs:88–98` already sorts `RankRowDto` by `(Reverse(solved_count), total_penalty_mins, last_ac_at, user_id)` and exposes `last_ac_at`, `problems[].title`, `cached_at`, `cache_expires_at`, and `server_time` in `ContestRankDto`. `RankCellDto` intentionally tracks scored outcomes (`is_solved`, `wrong_tries`, where non-penalized verdicts like `CE` do not increment `wrong_tries`). Per Owner decision `e1329` (Option A), the existing API DTO stays unchanged and frontend attempt counters/filters explicitly use the scored-attempt metric (`is_solved || wrong_tries > 0`).
- Existing frontend contracts in `openspec/specs/contest-rank-and-clarifications/spec.md`, `ContestViews.test.ts`, and `RankingComponent.test.ts` rely on:
  - Exact 5 leading column header texts `['排名', '用户名', '姓名', '总时间', 'AC']` and plain numeric/text cells `['1', 'alice', 'Alice']` in `tbody td`.
  - Exact countdown/ready labels `"数据更新倒计时: N秒"` and `"可获取最新数据"`, with zero active timers when timestamps are expired/missing or after unmount.
  - Direct top-right manager export buttons labeled `导出已做名单`, `导出未做名单`, and `导出全部名单` (hidden from non-managers) exporting from all scoreboard pages with original 1-based ranks.
  - Default page size `20`.

## Goals / Non-Goals

- **Goals**:
  - Show problem title cleanly in `ProblemSubmission.vue` dialog header for both practice and contest problems without breaking existing `{ id, languages }` callers.
  - Confirm and regression-lock the backend multi-problem `last_ac_at` tie-break rule (`solved_count DESC, total_penalty_mins ASC, last_ac_at ASC, user_id ASC`).
  - Deliver all five requested `RankingComponent.vue` UX/visual upgrades purely on the frontend using the Owner-approved scored-attempt metric (`e1329`), preserving 100% compatibility with existing API contracts, timer semantics, and Excel export rules.
  - Gate implementation behind (1) GPT6.3 `PLAN_APPROVED` and (2) an interactive HTML page Demo reviewed and explicitly approved by the Owner.
- **Non-Goals**:
  - Changing `ContestRankDto` / `RankCellDto` / OpenAPI / TS contracts or database schema (CE-only non-penalized submissions remain indistinguishable from zero-submission rows by design under Option A).
  - Changing `rankExport.ts` workbook format or column layout.
  - Switching ranking numbering to competition-tie (`1, 1, 3`) numbering; rows keep deterministic 1-based scoreboard order matching `rankExport.ts` and existing tests.

## Decisions

1. **Problem Submission Dialog Header (`ProblemSubmission.vue`)**:
   - Extend prop type cleanly with optional `title?: string` and `display_id?: string | null`.
   - Compute badge text:
     - When `contestId !== undefined` and `problem.display_id?.trim()` is present: `题目 ${displayId}` (e.g., `题目 A`).
     - Otherwise, if `problem.display_id?.trim()` is present: `题目 #${displayId}` when purely ASCII digits, or `题目 ${displayId}` when prefixed (e.g., `P1000`).
     - Fallback when `display_id` is absent: `题目 #${problem.id}` (preserving existing test assertion `'题目 #9'`).
   - When `problem.title?.trim()` is non-empty, render `<span class="min-w-0 truncate text-sm font-medium text-muted-color" :title="trimmedTitle">{{ trimmedTitle }}</span>` right beside the badge inside the `flex min-w-0 items-center gap-2.5` header container.

2. **Backend Tie-Break Verification & Regression Lock (`rhenium-contest`, Codex `gpt-6.2-sol`)**:
   - Audit `scoreboard.rs` and `service.rs` to verify:
     - Submissions are processed in deterministic `(created_at, id)` ascending order;
     - Only the first `Accepted` per `(user_id, problem_id)` updates `solved_count`, `total_penalty_mins`, and `row.last_ac_at = Some(sub.created_at)`;
     - Post-AC submissions (`Accepted`, `WrongAnswer`, etc.) never alter `last_ac_at` or penalty;
     - Sorting uses `(Reverse(solved_count), total_penalty_mins, last_ac_at, user_id)`, where `solved_count > 0` guarantees `Some(t1) < Some(t2)` ranks the earlier last-AC timestamp strictly ahead regardless of `user_id`.
   - Add dedicated tests in `backend/crates/rhenium-contest/tests/contest_core.rs` covering:
     - Multi-problem tie-break: Participant A (higher `user_id`) solves P1 at minute 10 with 1 penalized WA (`30` mins) and P2 at minute 20 with 0 WA (`20` mins) -> `solved_count = 2, total_penalty_mins = 50, last_ac_at = +20m`; Participant B (lower `user_id`) solves P1 at minute 10 (0 WA) and P2 at minute 40 (0 WA) -> `solved_count = 2, total_penalty_mins = 50, last_ac_at = +40m`; Participant A also submits a duplicate `Accepted` at minute 45 -> Participant A stays ranked ahead of Participant B and `last_ac_at` remains `+20m`;
     - Sub-minute `created_at` tie-break with identical floored solve minutes and penalties;
     - Zero-solved rows (`last_ac_at = None`) always rank below solved rows and break ties deterministically by `user_id`.

3. **Contest Scoreboard Frontend Upgrade (`RankingComponent.vue`, Gemini)**:
   - **Responsive Full-Width Layout & Frozen Columns**:
     - Use `class="w-full"` on `DataTable` with `scrollable` and `tableClass="w-full"`.
     - Track desktop breakpoint via `window.matchMedia('(min-width: 768px)')` (defaulting to `true` if `matchMedia` is unavailable in JSDOM, cleaning up listener on unmount):
       - On desktop (`>= 768px`): set `:frozen="freezeSummaryColumns"` (`true`) on the 5 leading columns (`排名`, `用户名`, `姓名`, `总时间`, `AC`) with bounded column widths (e.g., `排名` 64px, `用户名` 112px, `姓名` 136px with `truncate` + `:title` for long nicknames, `总时间` 84px, `AC` 64px — total ~460px) and explicit opaque semantic backgrounds (`bg-surface-0 dark:bg-surface-900` on body cells, `bg-surface-50 dark:bg-surface-800` on header cells) so scrolled problem cells never bleed through.
       - On narrow viewports (`< 768px`, including `375px` mobile): set `freezeSummaryColumns = false` (no frozen columns) so the entire table scrolls horizontally smoothly and users can view and click both the first and last problem columns even with long nicknames and many problems, with zero sticky occlusion in light or dark themes.
     - Keep exact 5 leading header labels `['排名', '用户名', '姓名', '总时间', 'AC']` and clean text values (`'1'`, `'alice'`, `'Alice'`) using CSS badge styling for ranks 1–3 (no emoji injected into `td.textContent`).
   - **Unified Scored-Attempt Metric (`is_solved || wrong_tries > 0`, Owner `e1329` Option A)**:
     - Define helper `hasScoredAttempt(cell) = cell.is_solved || cell.wrong_tries > 0`.
     - **Problem Column Headers**: Render `<RouterLink :to="{ name: 'ContestProblem', params: { contestId, seq: problem.display_seq } }">` displaying `sequenceLabel(problem.display_seq)` with `:title` showing `${problem.title}（AC ${ac} / 计分尝试 ${attempted} 人，仅统计 AC 或有计罚错误）` and `aria-label`. Below the problem letter, show compact `${ac} / ${attempted}` computed per-problem, deduplicated per participant across the full `rankedRows` (unaffected by client-side search, filter, or pagination).
     - **Search & Status Filter**: Client-side `searchQuery` (case-insensitive trimmed match against `username` or `nickname`) and `rowFilter: 'all' | 'solved' | 'scored'` labeled `全部` / `仅看有 AC` / `仅看有计分记录` (with tooltip explaining `仅看有计分记录` includes participants with AC or penalized wrong attempts and excludes CE-only/no-attempt rows). Filtering always operates on `rankedRows` so every row preserves its original 1-based `row.rank`. Watch `[searchQuery, rowFilter, contestId]` to reset `first = 0` (and reset `searchQuery = ''`, `rowFilter = 'all'` on `contestId` change).
     - **Manager Exports**: Keep `导出已做名单`, `导出未做名单`, and `导出全部名单` as a compact outlined button group in the top-right header when `canManage` is true, always exporting from the full un-filtered `rank` response.
   - **Visuals, Theme & Tie-Break Visibility**:
     - Remove all hardcoded `#F8F8F9` inline `headerStyle` and stale `bg-red-400`; use PrimeVue/Tailwind semantic surface, border, and text classes supporting both light and dark modes.
     - Tighten problem cell height to `min-h-[3.5rem]` (~56px) with high-contrast semantic colors: First Blood (rich emerald + `1st` badge), Solved (soft emerald + `HH:MM` elapsed time + tries count), Attempted/WA (soft rose + wrong tries count).
     - Keep a persistent subtle highlight class on the current user's row (`user_id === auth.state.user?.id`), and layer a 3-second focused highlight when「定位到我」is triggered. Clicking「定位到我」automatically resets `searchQuery` and `rowFilter` if the current user is filtered out, jumps `first` to the user's page, and smooth-scrolls to the row.
     - Attach a `title` tooltip on the 「总时间」 cell showing formatted `最后 AC 时间` (from `row.last_ac_at`) when present so tie-break ordering is transparent.
   - **Summary Strip, Cache Metadata, Opt-in Auto-Refresh & States**:
     - Render a compact personal rank bar above the table when `selfRow` exists (`我的排名 #N · AC X · 总罚时 Y 分钟` +「定位到我」button).
     - Preserve exact `"数据更新倒计时: N秒"` and `"可获取最新数据"` labels and zero-extra-timer behavior. Display static `上次更新: HH:MM:SS` formatted from `rank.cached_at` when valid (no extra interval timer).
     - Provide an opt-in「自动刷新」toggle (`autoRefresh = ref(false)`). Switching `contestId` unconditionally resets `autoRefresh = false` and clears all timers so an old contest's timer can never trigger a request for the new contest. When `autoRefresh` is enabled and a positive server-anchored countdown (`expiresMs > serverMs`) finishes ticking down to `0` (and `!loading`), trigger `reload()` once. When timestamps are missing, invalid, or already at/past expiry (`expiresMs <= serverMs`), auto-refresh MUST NOT loop-reload.
     - Render structured error card (with failure message +「重试」button) on initial load error, structured `#empty` panel distinguishing empty scoreboard vs zero search/filter matches (with「清空筛选」button), and `:rowsPerPageOptions="[10, 20, 50, 100]"` with default `20`.

## Risks / Trade-offs

- **CE-only visibility under Option A (`e1329`)**: Because `RankCellDto` does not store non-penalized attempts (`CE`/`SE`), CE-only participants cannot be distinguished from zero-submission participants. Mitigation: explicit labels (`仅看有计分记录`, `AC / 计分尝试人数`) and tooltips clearly state the scored-attempt scope.
- **Auto-refresh loop guard & contest switch safety**: If `v2_read_enabled` is `false` (`cache_expires_at == server_time`) or timestamps are invalid, an unguarded auto-refresh would hammer the API; switching contests while a timer is active could fire a stale reload. Mitigation: auto-refresh triggers ONLY when a positive countdown transitions to `0`, and switching `contestId` synchronously clears timers and resets `autoRefresh = false`.
- **Narrow-screen & dark-mode frozen-column usability**: Freezing 5 columns on a `375px` screen would consume the entire viewport and hide problem columns; transparent sticky cells would overlap scrolled content. Mitigation: disable freezing below `768px`, constrain desktop frozen column widths with nickname truncation, apply explicit opaque semantic backgrounds in light/dark modes, and verify `375px` + long-nickname + multi-problem scrolling in both the Demo and component tests.
- **Router link resolution in unit tests**: Adding `RouterLink` to `ContestProblem` in problem column headers requires test routers in `RankingComponent.test.ts` (and `ContestViews.test.ts` when `problems` is non-empty) to register the `ContestProblem` route.
- **Role split & governance**: Per Owner instruction `76096185`, backend audit/tests go to Codex (`gpt-6.2-sol`) and frontend edits are performed directly by Gemini, only AFTER GPT6.3 returns `PLAN_APPROVED` AND Owner approves both this finalized plan and the interactive HTML Demo.
