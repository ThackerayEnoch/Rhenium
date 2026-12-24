# Change: Part C — Admin User Toolbars, Legacy Account Generator, PrimeVue DatePicker & Compact Colorful Dashboard

## Why

Six Classic administration surfaces still lag behind the legacy operator ergonomics and visual balance: (1) `UserList` and `UserIPWhitelist` search/action bars wrap inconsistently and `UserList` renders「详情」as a borderless text link next to solid action buttons; (2) `UserImport` shows a verbose timezone string (`2030-12-23 00:00 Asia/Shanghai (UTC+08:00)`) on native date inputs instead of a clean PrimeVue `DatePicker`; (3) `UserGenerate` still exposes an extra「统一自定义」mode and asymmetric 3-column inputs instead of the legacy 3-option layout with an unambiguous zero-secret default-password notice; and (4) `DashboardView` displays「本地日」/「上次收到」headers, an orphan collapsed scale card, tall empty vertical gaps, and unbounded log lists that stretch the page.

## What Changes

- **Items 8 & 9 — `UserList.vue` Toolbar & Default PrimeVue「详情」Button**:
  - Size the `InputGroup` search input to comfortably fit ~25 characters (`sm:w-[19rem]`) on the same horizontal row as the「+ 创建」button at desktop/tablet widths (wrapping cleanly at 390px without overflow).
  - Style「详情」as a default solid PrimeVue `<Button>` matching sibling action button height/alignment while preserving `aria-label`, `aria-haspopup="dialog"`, and focus restoration.
- **Item 10 — `UserImport.vue` / `BulkUserSettings.vue` PrimeVue `DatePicker`**:
  - Replace native `<InputText type="date" / "datetime-local">` with PrimeVue `<DatePicker>` (`dateFormat="yy/mm/dd"`, plus `showTime hourFormat="24"` in generator mode) and remove the verbose timezone summary string from the main toolbar while retaining resolved local time & zone inside the confirmation dialog.
- **Item 11 (Q3) — `UserGenerate.vue` 100% Legacy Layout & 3 Modes Only**:
  - Remove `CUSTOM_UNIFORM`（「统一自定义」）from `UserGenerate` (`generatorModeOptions` keeps strictly `随机生成` / `默认密码` / `手动输入`; workbook import retains its existing 3 workbook modes).
  - Match the legacy `UserGenerate.vue` layout (3 equal-height `rows="10"` columns with `密码设置` + `<Select>` above Col 2's always-present `<Textarea>`, inline `过期时间` `<DatePicker>` + `首次登录需要修改密码` `<ToggleButton>`, bottom `生成结果 · 共 N 个账号` bar with `复制JSON`/`导出数据`/`保存用户` + 2-column `DataTable` & `h-[480px]` JSON `<pre>`).
  - Maintain zero shared secret in browser DOM/requests/exports: disabled Col 2 `<Textarea>` stays empty (`""`) and displays a clear non-misleading placeholder in `OWNER_DEFAULT` mode explaining that the server-configured fixed initial password applies (not the placeholder text itself, with forced first change).
- **Item 12 — `UserIPWhitelist.vue` Single Horizontal Toolbar**:
  - Place the ~25-character `InputGroup` search box, status `Select`,「新增IP规则」, and「刷新」on one horizontal row at desktop widths, wrapping cleanly on 390px without horizontal overflow.
- **Item 19 — Compact Colorful Admin Dashboard Redesign**:
  - Remove「本地日」from `DashboardView.vue` and「上次收到」from `MonitorStatus.vue` (retaining loading, `数据已陈旧`, and independent retry).
  - Redesign `DashboardView.vue` and its subcomponents into a balanced 3-row colorful PrimeVue + PrimeIcons + modular `echarts/core` layout: Row 1 = 4 equal-height core metric cards (integrating site scale counts and removing the orphan `<details>` block); Row 2 = balanced 24h trend & today's distribution ECharts cards plus compact 1/3 scrollable Active Contests & 2/3 System Health; Row 3 = 2/3 Error Logs & 1/3 Important Operations cards with fixed-height internal vertical scroll containers (`h-[380px] overflow-y-auto`) capped at max 50 items each.

## Impact

- Frontend-only change (zero backend, DB, Compose, or OpenAPI contract modifications).
- Affected specs (2): `classic-admin-users`, `classic-admin-dashboard`.
- Affected areas: `frontend/src/features/admin/{bulkUserSettings.ts,bulkUserSettings.test.ts}` and `frontend/src/themes/classic/pages/admin/{user,monitor}/**`.
