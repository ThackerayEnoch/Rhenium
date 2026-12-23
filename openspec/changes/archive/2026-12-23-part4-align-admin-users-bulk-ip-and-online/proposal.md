# Proposal: Part 4 — Admin User List/Details, Initial Password Helper, Bulk Import/Generator Legacy Alignment, Full-Width IP Whitelist & Online Users

## Why

Part 4 completes the final six items of Owner's 25-item Rhenium overhaul (Items 19–24; Owner Q4 & Q5 confirmed in `e972`):
1. **User list search & details polish (Item 19)**: `UserList.vue` renders a separate input and plain text search button instead of a cohesive PrimeVue `InputGroup`, and `UserListRowDetails.vue` uses a plain unstyled `<dl>`/`<img>`/`<ul>` inside the dialog instead of PrimeVue visual components.
2. **Reset password initial-password helper (Item 20 / Q4 & `e1055`)**: Admins frequently reset student passwords to the site's standard initial password. To satisfy Rhenium's zero-secret-in-browser contract (`user-admin-management` / `user-auth-lifecycle`), Owner confirmed (`e1055`) that clicking "设置为初始密码" switches the reset dialog into an explicit pending confirmation state ("使用服务端固定初始密码，首次登录强制改密") with zero plaintext or Base64 in browser artifacts; clicking "确认修改" invokes the backend's restricted `FixedInitialPassword` configuration and revokes active sessions.
3. **Import users & batch generator alignment (Items 21–22 / Q5)**: `BulkUserSettings.vue` uses raw HTML controls placed outside the import card, while `UserGenerate.vue` lacks the legacy 3-column layout with per-line manual password mode, inline PrimeVue controls, and unified copy-JSON / export-Excel / save workflow — yet any legacy alignment must strictly preserve Rhenium's 500-row cap, missing-field validation, CSPRNG 10-char random passwords, and transient credential-safety guarantees.
4. **IP whitelist full-width legacy layout (Item 23)**: `UserIPWhitelist.vue` is width-capped (`container mx-auto`), splits search and filters across two toolbars with a raw `<select>`, renders an 11-column table, and forces admins to scroll to a separate bottom strip for view/edit/toggle/reset actions.
5. **Online users completeness (Item 24)**: `GET /api/admin/online-users` omits user `nickname`, configured `token_ttl_secs`, and global `online_admin_count`, leaving the "在线管理员" card blank (`&nbsp;`), the nickname column empty, and the TTL progress bar an empty 4px spacer `<div>`.

## What Changes

- **Block 4A (Backend & Contracts — Items 20, 22, 24)**:
  - Add `ResetPasswordMode::OwnerDefault` (`"OWNER_DEFAULT"`, mutually exclusive with `reset_password`) to `PUT /api/admin/users/{id}` using the existing restricted `FixedInitialPassword` server config, setting `password_initialized = false` and `must_change_initial_password = true`, revoking active sessions, returning `400 INITIAL_PASSWORD_MODE_UNAVAILABLE` when unconfigured, and never echoing credentials.
  - Add `InitialPasswordMode::ManualPerRow` (`"MANUAL_PER_ROW"`) to `POST /api/admin/users/import` so per-line manual passwords are explicitly validated against the password policy for every row, reject missing/weak/reserved passwords before any write, and return zero credentials in the response.
  - Enrich `GET /api/admin/online-users`: add `nickname` to `OnlineUserDto` (single batch PG query per page, falling back to `username`), expose `OnlineUsersPageDto` (backward-compatible superset of `PageData<OnlineUserDto>` computing `total`, `total_pages`, `items`, and `online_admin_count` from one consistent filtered snapshot of `OnlineTokenIndex` without `KEYS *`, plus `token_ttl_secs` from `SessionConfig`).
  - Sync OpenAPI and TypeScript contracts (`make sync-contracts && make verify-contracts`, keeping 96 paths / 117 operations).
- **Block 4B (Admin User Frontend — Items 19–24)**:
  - Upgrade `UserList.vue` search bar to PrimeVue `InputGroup`, add zero-plaintext "设置为初始密码" confirmation-mode toggle (no auto-submit, sending `reset_password_mode: 'OWNER_DEFAULT'` only on explicit "确认修改") to the reset-password dialog, and redesign `UserListRowDetails.vue` with PrimeVue `Avatar`, `Tag`, and structured sections while preserving all `AdminUserDto` fields and `320px`/`375px` accessibility.
  - Upgrade `BulkUserSettings.vue` to PrimeVue 4 controls integrated cleanly into `UserImport.vue`; rebuild `UserGenerate.vue` with legacy 3-column layout (`用户名` | `密码设置` with `随机生成`/`默认密码`/`统一自定义`/`手动输入` | `昵称`), strict original-line-index pairing, isolated transient manual-password map, inline PrimeVue expiry/first-change controls, and confirmed-result `复制JSON`/`导出数据`/`保存用户` actions with strict credential-safety (never displaying or exporting plaintext passwords in preview or unconfirmed state, and never exposing manual-per-row mode on workbook import).
  - Remove `container mx-auto` from `UserIPWhitelist.vue`, unify into one PrimeVue toolbar with always-visible "新增IP规则" (with user selector inside editor) and compact 8-column table with inline version-checked toggle/view/edit/reset actions (no delete endpoint).
  - Wire `OnlineUsers.vue` to display `online_admin_count`, `nickname`, and clamped severity-colored PrimeVue `<ProgressBar>` (`<300s` red, `<900s` orange, else green) plus error retry.

## Impact

- **Backend**: `rhenium-auth` (`SessionStore` online admin count & `token_ttl_secs`), `rhenium-user` (`admin/{dto,import}`, `security/{dto,service,mod}`), `rhenium-api` OpenAPI schema & contract sync. No DB migration required.
- **Frontend**: `frontend/src/themes/classic/pages/admin/user/**` and `frontend/src/features/admin/**`.
- **Specs**: Updates `user-admin-management`, `user-security-audit`, and `classic-admin-users`.
