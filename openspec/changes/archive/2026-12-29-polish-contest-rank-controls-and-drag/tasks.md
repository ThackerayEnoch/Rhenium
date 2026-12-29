# Tasks

## 1. Frontend Implementation (Gemini)

- [x] 1.1 Add `PenaltyUnit`, `formatPenalty`, and semantic cell markers (`rank-cell-fb`/`rank-cell-ac`/`rank-cell-wa`) to `rankingModel.ts`.
- [x] 1.2 Update `RankingToolbar.vue` with `显示用户名` toggle (default off), `总时间` unit switcher (`分` / `时:分`), conditional manual `刷新` button (`v-if="!autoRefresh"`), and fixed-width (`min-w-[9.5rem]`) jitter-free countdown/ready status badge.
- [x] 1.3 Update `RankingComponent.vue` with `showUsername = ref(false)`, `autoRefresh = ref(true)` (with positive-cooldown resume, zero-cooldown loop guard, and contest-switch safety), `penaltyUnit = ref<PenaltyUnit>('minutes')`, mouse click-and-drag horizontal scrolling on `.rank-problem-col` (5px threshold, click suppression, unmount cleanup), explicit frozen-column `z-index` layering without `opacity-90` bleed-through, full-bleed `<td>` problem cell backgrounds without top/bottom gaps, and restored original parent spacing in `homeworkDetail.vue`.

## 2. Tests & Verification

- [x] 2.1 Update `ContestViews.test.ts` and `RankingComponent.test.ts` to cover default-hidden username toggle, default-on auto-refresh hiding manual refresh and resuming after manual expiry without zero-cooldown loops, penalty unit switching (`分` / `时:分`), and mouse drag-to-scroll + click suppression vs normal click on problem columns.
- [x] 2.2 Run `vp check`, targeted Vitest suites (`RankingComponent.test.ts`, `ContestViews.test.ts`, `ProblemSubmission.test.ts`), `vp build`, SFC style verification, real headless Chrome Playwright verification (restored parent padding, stable status-pill width across countdown->ready transition, frozen column z-index & `elementFromPoint` occlusion check with zero bleed-through on `姓名` during horizontal drag, full-bleed AC/WA/FB cell height matching `<td>` top/bottom with 0px gap, username toggle frozen offsets, and drag vs click), `make verify-contracts`, and `make openspec-check`.
- [x] 2.3 Verify empty staging area and 5 excluded files unchanged, record Neon dual-axis review, and send `READY_FOR_FINAL_REVIEW` to `bot:GPT6.3`.
