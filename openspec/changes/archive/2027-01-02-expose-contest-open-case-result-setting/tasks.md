# Tasks: Expose Contest `open_case_result` Toggle Under Advanced Settings

## 1. Composable State, Hydration & Edit Save Wiring (Frontend — Gemini)
- [x] 1.1 Add `openCaseResult = ref(false)` to `useAdminContestForm` in `frontend/src/features/admin/contestForm.ts`, expose it on the return object, and hydrate `openCaseResult.value = current.open_case_result` inside `load()` for both edit and copy flows.
- [x] 1.2 Wire `open_case_result: openCaseResult.value` into `ContestWrite` in `save()`. On edit core update, check net local change (`openCaseResult.value !== (detail.value?.open_case_result ?? false)`) so `sentCore.open_case_result` uses the draft only on a net local edit and preserves `latest.open_case_result` otherwise (including untouched or toggled-then-reverted), while always preserving `latest.code_share`; after confirmed `updateAdminContest`, synchronize `openCaseResult`, `detail.value`, and `savedCore` to `sentCore` (leaving them unchanged on failure).

## 2. Contest Form Advanced Settings UI (Frontend — Gemini)
- [x] 2.1 Add the「是否开放测试点判题详情」`ToggleSwitch` (`input-id="contest-open-case-result"`, disabled when `!canEditCore || action.busy.value`) and concise explanation note inside the existing `v-if="canEditCore"` → `v-show="advancedExpanded"` advanced settings block in `frontend/src/themes/classic/pages/admin/contest/ContestForm.vue`.

## 3. Automated Tests, Browser Check & Verification Gates (Frontend — Gemini)
- [x] 3.1 Extend `frontend/src/themes/classic/pages/admin/contest/ContestForm.test.ts` to verify:
  - fresh create defaults `open_case_result` to `false` and sends `true` when toggled under「高级设置」even after collapsing the section;
  - edit concurrent preservation in both directions: load `true` → pre-update GET returns `false` (and load `false` → pre-update GET returns `true`), edit only title while collapsed, assert `PUT` uses `latest.open_case_result` (and preserves `latest.code_share`), expanding「高级设置」displays that confirmed latest value, and a second Save sends no redundant core `PUT`;
  - edit explicit toggle (`false` → `true` alone) submits `open_case_result: true` while preserving `latest.code_share`, toggling then reverting (`true` → `false` → `true`) with title edit is treated as unchanged (`latest.open_case_result` preserved), `PUT` failure retains draft without advancing baselines, and untouched core fields skip `PUT` on roster-only save;
  - copy hydrates source `open_case_result` (`true`) and supports overriding to `false` before create;
  - roster-only collaborator (`canManage && !canEditCore`) does not render the `open_case_result` control.
- [x] 3.2 Run repository verification gates and headless Chrome visual check (light/dark, collapsed vs expanded「高级设置」):
  - `cd frontend && pnpm exec vp check`
  - `cd frontend && pnpm exec vp test run src/themes/classic/pages/admin/contest/ContestForm.test.ts`
  - `cd frontend && pnpm exec vp build`
  - `make openspec-check`
  - `git diff --check`
  - Headless Chrome verification against built `frontend/dist` confirming collapsed-by-default advanced settings, toggle interaction, zero console/runtime errors, and zero horizontal overflow.

## Known Baseline Debt
- Backend tests, database migrations, and contract regeneration are not modified or required by this frontend-only change (`contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` remain untouched).
