# Proposal

## Why

In `/admin/users/import?mode=generate`, first-login password change is currently enabled by default even when administrators generate or enter initial passwords for contest or temporary accounts, requiring an extra toggle click on every batch. In addition, the export confirmation dialogs use overly verbose prose, and the preview panel shows a multi-sentence chunking disclaimer paragraph for batches over 100 users that clutters the workflow.

## What Changes

- **Account generator default first-change off (import unchanged)**: Default `首次登录需要修改密码` (`firstChange`) to `false` on `/admin/users/import?mode=generate` (on initial entry, route switch into generate mode, and after switching away from `OWNER_DEFAULT`), while `OWNER_DEFAULT` still enforces forced first-login password change (`true`, disabled toggle) and `/admin/users/import` keeps its existing `true` default unchanged.
- **Concise, direct export confirmation dialogs**: Simplify the pre-import draft Excel export confirmation dialog in `BulkUserPreview.vue` and the post-import confirmed random-password Excel confirmation dialog/banner in `BulkUserResult.vue` to short, plain, direct Chinese copy while retaining essential security facts (uncreated vs created state, plaintext password sensitivity, local/external file storage, and immediate clearing after confirmed download).
- **Remove verbose multi-chunk submission notice**: Remove the idle pre-submit multi-chunk description block (`当前共 X 名用户，将按每片 100 人顺序分 Y 片提交。提交前会先执行全量冲突预检；自第 101 行起跨分片无法整批回滚，若中途失败或超时将立即停止后续分片。`) from `BulkUserPreview.vue` while keeping full-batch preflight, sequential 100-item chunking, live progress, and halt/retry behavior completely intact.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `classic-admin-users`: Update account generator default first-change state (off by default, import unchanged), concise export confirmation copy, and removal of the verbose idle multi-chunk disclaimer while preserving all bulk security and execution guarantees.

## Impact

- **Affected frontend files (implementation phase only, after plan approval)**:
  - `frontend/src/themes/classic/pages/admin/user/UserImport.vue`
  - `frontend/src/themes/classic/pages/admin/user/BulkUserPreview.vue`
  - `frontend/src/themes/classic/pages/admin/user/BulkUserResult.vue`
  - `frontend/src/themes/classic/pages/admin/user/UserGenerate.test.ts`
  - `frontend/src/themes/classic/pages/admin/user/UserImport.test.ts`
- **Out of scope / untouched**: Backend Rust crates, database schema, OpenAPI contracts (`contracts/openapi.json`, `frontend/src/api/generated/schema.d.ts`), `BulkUserSettings.vue` layout, `userImport.ts` / `bulkUserResult.ts` runtime chunking and credential-wiping logic, and spreadsheet import's forced first-change default.
