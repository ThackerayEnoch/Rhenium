# Tasks

## Implementation

- [x] 1. Remove `RuleGeneratorConfig`, `generateRuleUsers`, `generateByRule`, and `'rule'` draft source from `frontend/src/features/admin/userImport.ts`.
- [x] 2. Simplify `frontend/src/themes/classic/pages/admin/user/UserGenerate.vue` into a symmetric Step 1 (`账号策略设置`, co-locating `密码方式`, `过期时间`, and `首次登录需要修改密码`) + Step 2 (`逐行粘贴账号`) workspace without rule-based generation controls or a top-right header mode selector.
- [x] 3. Redesign `frontend/src/themes/classic/pages/admin/user/BulkUserSettings.vue`, `UserImport.vue`, and `BulkUserPreview.vue` empty-state copy so policy settings live in a dedicated card outside `FileUpload`'s `#header` with responsive light/dark styling.
- [x] 4. Update unit and component tests in `userImport.test.ts`, `UserGenerate.test.ts`, and `UserImport.test.ts` to cover the direct paste generator and separated import layout while preserving all security and chunking regressions.

## Verification

- [x] `pnpm --dir frontend exec vp check`
- [x] `pnpm --dir frontend exec vp test run src/features/admin/userImport.test.ts src/features/admin/bulkUserResult.test.ts src/features/admin/bulkUserSettings.test.ts src/themes/classic/pages/admin/user/UserGenerate.test.ts src/themes/classic/pages/admin/user/UserImport.test.ts src/themes/classic/pages/admin/user/UserList.test.ts`
- [x] `pnpm --dir frontend exec vp build`
- [x] `make verify-contracts`
- [x] `make openspec-check`
- [x] `git diff --check`
- [x] Headless Chrome visual inspection across desktop light/dark and mobile viewports (`390×844` zero horizontal overflow).
