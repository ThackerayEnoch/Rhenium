# Design: Expose Contest `open_case_result` Toggle Under Advanced Settings

## Context & Verified Current Behavior

1. **Backend & Authz Already Complete (Zero Backend Changes Needed)**:
   - `POST /api/admin/contests` and `PUT /api/admin/contests/{id}` (`backend/crates/rhenium-contest/src/contest/dto.rs`, `service.rs`) accept `open_case_result: bool` (defaulting to `false` on deserialize) and persist it to `contest.open_case_result`.
   - `PUT /api/admin/contests/{id}` bumps `contest_meta` cache epoch inside the same transaction and invalidates `RedisKey::ContestInfo(id)` post-commit.
   - `GET /api/submissions/{id}` (`backend/crates/rhenium-submission/src/query/detail.rs`, `shared.rs`, `rhenium-infra/src/authz_read/queries.rs`) includes `(9, 'contest_meta', r.contest_id)` in the `AuthzResource::Submission` projection epoch vector, so toggling `contest.open_case_result` immediately invalidates cached `submission:detail` decisions without extra backend cache plumbing.
   - `frontend/src/features/admin/contests.ts` (`toggleVisibility`) already fetches `getAdminContest` and preserves `open_case_result: current.open_case_result`.

2. **Current Frontend Gap**:
   - `frontend/src/features/admin/contestForm.ts` has no reactive ref for `open_case_result`.
   - Line 1016 hardcodes `open_case_result: detail.value?.open_case_result ?? false`.
   - Line 1042 explicitly overrides `open_case_result: latest.open_case_result` when calling `updateAdminContest`.
   - `frontend/src/themes/classic/pages/admin/contest/ContestForm.vue` only renders「是否在排行榜中隐藏管理人员」and「协助用户」inside the `v-if="canEditCore"` → `v-show="advancedExpanded"` container.

## Design Decisions

### 1. Composable State & Hydration (`frontend/src/features/admin/contestForm.ts`)
- Add `const openCaseResult = ref(false);` right beside `hideAdmin = ref(true);` and expose `openCaseResult` from `useAdminContestForm`.
- In `load()`:
  - When `sourceId !== undefined` (both **edit** `contestId !== undefined` and **copy** `copyFrom !== undefined`), hydrate `openCaseResult.value = current.open_case_result`.
  - `savedCore` (edit mode only) already includes `open_case_result: current.open_case_result` in canonical key order.
- In `save()`:
  - Build `body.open_case_result = openCaseResult.value`.
  - On **create** (`targetContestId === undefined`, including copy-to-create): `createAdminContest` sends `open_case_result: openCaseResult.value` (and continues sending `code_share: detail.value?.code_share ?? false`).
  - On **edit** (`targetContestId !== undefined`):
    - Compare `withoutPassword = JSON.stringify({ ...body, password: undefined })` against `savedCore`. Toggling `openCaseResult` alone makes `withoutPassword !== savedCore` evaluate `true` and enters the core update branch.
    - Fetch `latest = await getAdminContest(targetContestId, client)` and assert `latest.can_edit_core`.
    - Determine whether the user made a net local change to `openCaseResult` compared with the last confirmed baseline (`detail.value.open_case_result`):
      `const openCaseResultChanged = openCaseResult.value !== (detail.value?.open_case_result ?? false);`
      (Toggling and reverting back to the confirmed value yields `openCaseResultChanged === false`, so it is treated as unchanged.)
    - Construct `const sentCore: ContestWrite = { ...body, code_share: latest.code_share, open_case_result: openCaseResultChanged ? body.open_case_result : latest.open_case_result };`:
      - Unmanaged `code_share` is always preserved from `latest.code_share`.
      - When `openCaseResultChanged` is `true`, the user's explicit edit is submitted; when `false`, `latest.open_case_result` is preserved so editing an unrelated field (e.g. title) while「高级设置」is collapsed never overwrites a concurrent server flip (`true → false` or `false → true`).
    - Call `await updateAdminContest(targetContestId, sentCore, client)`.
    - After confirmation:
      - Synchronize `openCaseResult.value = sentCore.open_case_result` so expanding「高级设置」reflects the server-confirmed value (including when `latest.open_case_result` was preserved).
      - Update `savedCore = JSON.stringify({ ...sentCore, password: undefined })` (preserving canonical key order via spread over `body`) so subsequent saves without new core edits compute `withoutPassword === savedCore` and skip redundant `PUT` requests even when `latest.open_case_result` or `latest.code_share` changed concurrently on the server.
      - Update `detail.value` (when non-null) to sync `code_share: sentCore.code_share`, `open_case_result: sentCore.open_case_result`, `hide_admin_in_rank: sentCore.hide_admin_in_rank`, `is_visible: sentCore.is_visible`, `access_mode: sentCore.access_mode`, and `has_password`.
    - If `updateAdminContest` fails, none of `openCaseResult.value`, `detail.value`, or `savedCore` is mutated, preserving the user's draft for retry.
    - If `updateAdminContest` succeeds and a later step (collaborators or participants) fails, `openCaseResult.value`, `detail.value`, and `savedCore` are already synced and `confirmed` records `'比赛设置已保存'`, so retrying Save will not redundantly re-PUT core settings.

### 2. UI Control Placement & Accessibility (`frontend/src/themes/classic/pages/admin/contest/ContestForm.vue`)
- Inside the existing `<div v-if="canEditCore" class="mt-6">` → `<div v-show="advancedExpanded" :id="advancedId">` block, directly below「是否在排行榜中隐藏管理人员」and above「协助用户」:
  - Render `<label for="contest-open-case-result" class="text-gray-500">是否开放测试点判题详情</label>` with a concise help tooltip/caption (`关闭时普通用户仅可见总结果，开启后可查看逐个测试点判题状态与耗时内存，覆盖题目自身设置`) so staff clearly understand the contest-over-problem precedence.
  - Render `<ToggleSwitch v-model="openCaseResult" input-id="contest-open-case-result" :disabled="!canEditCore || action.busy.value" class="mt-2" />`.
- Because `v-show` keeps the DOM mounted and `openCaseResult` lives in `useAdminContestForm`, collapsing and re-expanding「高级设置」always preserves draft and hydrated values.
- Because the entire advanced section is gated by `v-if="canEditCore"`, roster-only collaborators never see or mutate `open_case_result`.

## Security, Compatibility & Rollback

- **Security / Authorization**: No RBAC weakening. Only `FullManage` staff (`canEditCore`) see the toggle and can call `PUT /api/admin/contests/{id}`; backend independently enforces `ContestPolicy::StaffFull` + `require_full_manage()`. Default remains `false` (closed by default, fail-safe for exams/contests).
- **Compatibility**: Zero API/schema/DB migration changes; works seamlessly with existing deployed backend.
- **Rollback**: Reverting the two frontend source files + test file restores previous UI behavior with zero data impact.
