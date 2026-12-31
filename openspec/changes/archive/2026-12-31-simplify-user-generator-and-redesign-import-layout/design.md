# Design: Streamlined Generator and Separated Import Layout

## Architecture & Component Boundaries

All changes stay strictly within the frontend classic admin user feature and views (`frontend/src/features/admin/userImport.ts` and `frontend/src/themes/classic/pages/admin/user/{UserGenerate,UserImport,BulkUserSettings,BulkUserPreview}.vue`). No backend routes, DTOs, or contract files are modified.

### 1. Direct Paste-Lines Account Generator (`UserGenerate.vue`, `userImport.ts`)

- Remove `RuleGeneratorConfig`, `generateRuleUsers`, `generateByRule`, and `'rule'` from `draftSource` (narrowed to `'paste' | 'file' | null`).
- Remove `SelectButton`, `InputNumber`, and all rule-form state from `UserGenerate.vue`.
- Present a symmetric multi-step workspace matching `/admin/users/import`:
  - Page header: title and concise subtitle (with `密码方式` moved out of the top-right header so operators do not overlook it).
  - Step 1 Card (`账号策略设置`): co-locates `密码方式` (`#generate-user-mode`: `随机生成` / `默认密码` / `手动输入`), `过期时间` (`#bulk-user-expiry` + `恢复默认到期`), and `首次登录需要修改密码` (`ToggleButton`) in a clean top-labeled 3-column responsive grid (`md:grid-cols-3`), with the `OWNER_DEFAULT` non-secret `role="note"` callout (`#generate-default-password-note`) directly underneath.
  - Step 2 Card (`逐行粘贴账号`): direct paste-lines grid (`用户名` + `昵称` in 2 columns; immediately expands `逐行密码` as a 3rd column strictly when `MANUAL_PER_ROW` is chosen in Step 1) and action bar (`应用到预览表` / `载入预览列表`).
  - Step 3: full-width `BulkUserPreview` and `BulkUserResult`.

### 2. Separated Spreadsheet Import Workspace (`UserImport.vue`, `BulkUserSettings.vue`)

- Remove `BulkUserSettings` from PrimeVue `FileUpload`'s `#header` slot.
- Structure `/admin/users/import` into distinct, responsive PrimeVue + TailwindCSS cards:
  - Page header with title and concise multi-file/limit guidance.
  - Step 1 Card (`导入策略设置`): renders `BulkUserSettings` in a top-labeled responsive grid (`初始化方式`, conditional `统一初始密码`, and `过期时间` with an aligned inline `恢复默认到期` button), eliminating wrap collisions.
  - Step 2 Card (`上传 Excel 工作簿`): wraps PrimeVue `FileUpload` where `#header` holds only `选择文件`, `解析文件`, `清空文件`, and a concise file count indicator; `#content` renders responsive file queue cards (`待解析文件` / `已解析文件`); `#empty` renders an inviting dropzone.
  - Step 3 Card: full-width `BulkUserPreview` and `BulkUserResult` below.

### 3. Preserved Security & Execution Invariants

- All credential lifecycle rules remain unchanged: in-memory-only random/manual passwords, `customFieldKey` / `passwordFieldKey` DOM remounting on `pagehide`/submit/mode/actor changes, `cache: 'no-store'` `/api/users/me` rechecks, 5-minute TTL synced between halted preview and confirmed result, strict HTTP 201 confirmation, 2,000-row 100-item chunking, full-batch 3-field deduplication, and `OWNER_DEFAULT` credential-free handling.
- Local calendar and DST validation in `BulkUserSettings.vue` (`DatePicker` raw text sync, `#bulk-user-expiry-error`, `已顺延至首个有效分钟`) is preserved verbatim.
