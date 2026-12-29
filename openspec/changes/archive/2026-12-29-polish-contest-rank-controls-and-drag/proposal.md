# Proposal

## Why

Following the Item #67 scoreboard upgrade, the Owner requested targeted usability and visual polish refinements for the Classic contest scoreboard (`4e0ee441` and browser-test follow-up `ea30e142`):
1. Hide the `用户名` column by default behind an explicit toggle switch (`显示用户名`, default off) to save horizontal space and avoid exposing student IDs/usernames unnecessarily on shared screens.
2. Enable `自动刷新` by default and hide the manual `刷新` button while auto-refresh is enabled, while stabilizing the status pill width so transitioning between `"数据更新倒计时: N秒"` and `"可获取最新数据"` never shifts adjacent controls.
3. Let users switch total penalty time (`总时间`) display between minutes (`分`, e.g., `182`) and hours:minutes (`时:分`, e.g., `03:02`).
4. Support mouse click-and-drag horizontal scrolling across the right-hand problem columns area while ensuring frozen summary columns sit cleanly above scrolled problem cells (no text bleed-through such as `1 try` appearing over `姓名`) and AC/WA/First-Blood cell backgrounds fill the full cell height with zero top/bottom white gaps.
5. Keep the original parent container spacing in `homeworkDetail.vue` (`p-6 my-3`) unchanged.

## What Changes

- Update `RankingToolbar.vue`, `RankingComponent.vue`, and `rankingModel.ts`:
  - Add `显示用户名` toggle (`showUsername = ref(false)`), conditionally rendering the `用户名` column while preserving manager Excel exports (`rankExport.ts`) and full search capability.
  - Default `自动刷新` (`autoRefresh`) to `true` (resetting to `true` on contest switch) while hiding the manual `刷新` button whenever `autoRefresh` is enabled; preserve the zero/invalid-cooldown loop guard and resume once if re-enabled after a positive cooldown already expired; assign a fixed minimum width (`min-w-[9.5rem]`) to the status badge so controls to its right never jitter.
  - Add a `总时间` unit switcher (`分` / `时:分`, default `分`) applying consistently to the table `总时间` column and personal rank summary strip.
  - Add mouse click-and-drag horizontal scrolling on the right-hand problem columns area (`.rank-problem-col`) with a 5px drag threshold, grab/grabbing cursor, link native-drag suppression, post-drag click suppression, and full window listener cleanup on unmount.
  - Layer frozen header/body columns explicitly above scrolled problem columns (`z-index: 4` / `2` vs `0`) and remove `opacity-90` stacking-context creation on attempt labels so dragged problem text never bleeds onto `姓名`.
  - Stretch problem cell backgrounds full-bleed across `<td>` height (`height: 1px` on `td.rank-problem-col`, `h-full` on inner flex box, plus `:has(.rank-cell-*)` background fill on `td`) so zero top/bottom gaps appear even when sibling cells in the same row are taller.

## Capabilities

### Modified Capabilities

- `contest-rank-and-clarifications` updates the Classic contest scoreboard requirements for default-hidden username toggle, default-on auto-refresh with hidden manual refresh and jitter-free status pill, total-time unit switch (`分` / `时:分`), mouse drag-to-scroll on problem columns, frozen-column stacking isolation, and full-bleed cell backgrounds.

## Impact

Frontend-only change (`RankingComponent.vue`, `RankingToolbar.vue`, `rankingModel.ts`, and Vitest suites `RankingComponent.test.ts` / `ContestViews.test.ts`). No `homeworkDetail.vue`, backend, database, or OpenAPI/TS contract changes.
