# Proposal: Simplify User Generator and Redesign Spreadsheet Import Layout

## Problem

1. The batch account generator (`/admin/users/import?mode=generate`) exposes a rule-based sequential generation tab alongside paste-lines entry, adding unnecessary UI chrome and dead code when operators directly paste account lists.
2. On the spreadsheet import page (`/admin/users/import`), `BulkUserSettings` (mode selector, uniform password input, expiry picker, and reset action) is embedded inside PrimeVue `FileUpload`'s `#header` slot next to file action buttons, creating crowded wrapping and visual clutter across light, dark, and narrow viewports.

## Scope

- Remove rule-based batch generation UI (`SelectButton`, parameter inputs, preview range) and dead code (`RuleGeneratorConfig`, `generateRuleUsers`, `generateByRule`, `'rule'` draft source) from the account generator, making paste-lines the direct single entry, and move `密码方式` out of the top-right page header into a prominent top `账号策略设置` card alongside `过期时间` and `首次登录需要修改密码`.
- Separate spreadsheet import policy controls (`BulkUserSettings`) into a dedicated PrimeVue + TailwindCSS card outside `FileUpload`'s `#header`, keeping the upload header strictly for file actions and queue summary.
- Refactor `BulkUserSettings.vue` into a clean, top-labeled responsive grid aligned with light/dark themes and mobile viewports.
- Update unit/component tests and verify via real headless Chrome screenshots across desktop light/dark and mobile viewports.

## Out of Scope

- Backend Rust crates, OpenAPI/ts-rs contracts, database migrations, and authorization/credential security invariants established in `0ddcc11`.
- Archiving this OpenSpec change or modifying `openspec/specs/**` directly.

## Affected Capabilities

- `classic-admin-users`

## Acceptance Criteria

1. `/admin/users/import?mode=generate` opens directly into paste-lines entry with zero rule-generation controls or dead code, preserving all three password modes, live preview, stable identity password binding, preflight, HTTP 201 chunked import, and credential cleanup invariants.
2. `/admin/users/import` renders a dedicated policy settings card separated from the clean `FileUpload` card (`#header` holds file controls only), with zero horizontal overflow at `390px` and crisp contrast in both light and dark themes.
3. `vp check`, targeted Vitest suites, `vp build`, `make verify-contracts`, and `make openspec-check` pass with 0 errors and 0 warnings.
