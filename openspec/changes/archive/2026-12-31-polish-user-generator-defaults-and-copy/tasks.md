# Tasks

## 1. Frontend Implementation (Gemini Direct Frontend Edit — After Plan Approval)

- [x] 1.1 Update `frontend/src/themes/classic/pages/admin/user/UserImport.vue` so `firstChange` initializes to `!generating.value` (`false` on `/admin/users/import?mode=generate`, `true` on `/admin/users/import`), resets to `!generating.value` on `entry` route transitions, and stops mutating `firstChange.value = true` when switching to `OWNER_DEFAULT` (relying on `mode === 'OWNER_DEFAULT' || firstChange` in `BulkUserSettings.vue` and `currentPolicy()`).
- [x] 1.2 Update `frontend/src/themes/classic/pages/admin/user/BulkUserPreview.vue` to shorten the pre-import draft Excel export confirmation dialog (`导出草稿 Excel（未创建）`, concise body, `取消` / `确认导出`) and remove the idle multi-chunk disclaimer block (`users.length > importChunkSize && runState.phase === 'idle'`).
- [x] 1.3 Update `frontend/src/themes/classic/pages/admin/user/BulkUserResult.vue` to shorten the confirmed random-password Excel export confirmation dialog and inline confirmation box (`下载随机密码 Excel`, concise body, `取消` / `确认下载`) while keeping all security rechecks and immediate credential clearing intact.

## 2. Automated Tests

- [x] 2.1 Update and expand `frontend/src/themes/classic/pages/admin/user/UserGenerate.test.ts` to assert:
  - Generator opens with `首次登录需要修改密码` OFF (`aria-pressed="false"`), preview policy shows `无需`, and submission sends `need_change_password: false` by default.
  - Switching to `默认密码` locks the toggle ON (`true`, disabled), and returning to `随机生成` / `手动输入` restores `false` (enabled).
  - Manually toggling `首次登录需要修改密码` ON sends `need_change_password: true` and still marks prior draft exports stale.
  - Draft and confirmed export dialogs show the concise copy and buttons (`确认导出` / `确认下载`).
  - Batches over 100 rows (e.g., 150 / 250 rows) do NOT display the removed idle multi-chunk description while preserving chunked submission (`确认分片导入（N 人）`), preflight, live progress, and halt/retry behavior.
- [x] 2.2 Update and expand `frontend/src/themes/classic/pages/admin/user/UserImport.test.ts` to assert spreadsheet import keeps `need_change_password: true` unchanged across modes (including `RANDOM_ALPHANUMERIC_10` and `OWNER_DEFAULT`), switches cleanly to/from `generate` with per-entry defaults (`false` on generate, `true` on import), shows the concise draft/confirmed export confirmations, and omits the removed idle multi-chunk description on >100-row uploads.

## 3. Verification Gates

- [x] 3.1 Run `pnpm --dir frontend exec vp check` (0 errors, 0 warnings).
- [x] 3.2 Run targeted Vitest suites (`UserGenerate.test.ts`, `UserImport.test.ts`, `bulkUserSettings.test.ts`, `bulkUserResult.test.ts`, `userImport.test.ts`, `UserList.test.ts`) — note: 2 unrelated baseline `AppShell` tests are known repo debt outside this change's scope.
- [x] 3.3 Run `pnpm --dir frontend exec vp build`, `make verify-contracts`, `make openspec-check`, and `git diff --check`.
- [x] 3.4 Capture real Headless Chrome verification screenshots of `/admin/users/import?mode=generate` (showing default-off toggle, >100-row preview without the removed multi-chunk paragraph, and the concise draft export modal) with 0 console/page errors and 0 horizontal overflow.
