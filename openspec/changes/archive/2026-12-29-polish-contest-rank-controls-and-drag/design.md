# Design

## Context

`RankingComponent.vue`, `RankingToolbar.vue`, and `rankingModel.ts` implement the upgraded Classic contest scoreboard mounted inside `homeworkDetail.vue` (`selectedTab === 'ranking'`, preserving original `p-6 my-3` parent spacing per `ea30e142`). Browser testing also surfaced three subtle layout issues: status-pill width jitter between countdown and ready states, `opacity-90` attempt text (`1 try`) painting over sticky frozen summary columns (`姓名`) during horizontal scroll because PrimeVue leaves `.p-datatable-frozen-column` at `z-index: auto`, and thin top/bottom gaps on 2-line AC/WA cells inside taller rows containing 3-line First Blood cells.

## Decisions

1. **Username Column Toggle (`showUsername`, default `false`)**:
   - Render a `显示用户名` `ToggleSwitch` (`#contest-rank-show-username`) in `RankingToolbar.vue`.
   - Conditionally render `<Column v-if="showUsername">` and key `<DataTable :key="`${showUsername}:${isDesktop}`">` with `RankingToolbar` mounted above `<DataTable>` so toggling preserves switch focus while cleanly recalculating PrimeVue sticky `left` offsets (4 frozen columns by default, 5 when enabled).

2. **Default-On Auto-Refresh, Conditional Manual Refresh & Jitter-Free Status Pill**:
   - Initialize `autoRefresh = ref(true)` and hide manual `刷新` when `autoRefresh` is `true`.
   - Track `positiveCooldownExpired` per snapshot: set only when a positive countdown (`expiresMs > serverMs`) reaches `0`, consumed once when firing `reload()`, and cleared on manual reload, contest switch, new snapshot, or unmount. Re-enabling `autoRefresh` after positive cooldown expiry fires one reload; zero/invalid cooldown never loops.
   - Give both countdown and ready status pills identical `inline-flex min-w-[9.5rem] items-center justify-center tabular-nums` sizing so controls to their right never shift horizontally when status text changes.

3. **Total Penalty Time Unit Switch (`分` / `时:分`)**:
   - Add `PenaltyUnit = 'minutes' | 'hhmm'` and `formatPenalty(minutes, unit)` in `rankingModel.ts`, wired to both table `总时间` cells and personal summary strip.

4. **Mouse Drag-to-Scroll, Frozen Column Stacking Isolation & Full-Bleed Cell Backgrounds**:
   - Mark dynamic problem columns with `rank-problem-col`, disable native drag ghosting (`:draggable="false"`), handle primary-button drag (`>= 5px` threshold) on `.p-datatable-table-container`, suppress trailing synthetic click once after an actual drag, and clean up listeners on contest switch/unmount.
   - Isolate stacking order explicitly: `thead th.p-datatable-frozen-column { z-index: 4 }`, `tbody td.p-datatable-frozen-column { z-index: 2 }`, `.rank-problem-col { position: relative; z-index: 0 }`, and remove `opacity-90` from the tries span (replacing hover `opacity-90` with `hover:brightness-95`) so scrolled problem text can never paint above frozen summary columns.
   - Eliminate top/bottom background gaps via `tbody td.rank-problem-col { padding: 0 !important; height: 1px; vertical-align: stretch }`, `h-full min-h-[3.5rem]` on the inner flex container, and `:has(.rank-cell-fb/.rank-cell-ac/.rank-cell-wa)` background fill on `td` itself (ordered after `self-user-row` / `current-user-row` so even current-user rows have seamless full-bleed verdict backgrounds).
