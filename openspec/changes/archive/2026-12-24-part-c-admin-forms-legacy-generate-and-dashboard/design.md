# Design: Part C — Admin User Toolbars, Legacy Account Generator, PrimeVue DatePicker & Compact Colorful Dashboard

## 1. Admin User List & IP Whitelist Toolbars (Items 8, 9, 12)

### 1.1 `UserList.vue` (Items 8 & 9)
- Toolbar (`#functionArea form`):
  - Use `flex flex-wrap sm:flex-nowrap items-center gap-3 p-2 sm:p-4` so the create button (`+ 创建`, height matched to PrimeVue inputs) and the search `<InputGroup class="w-full sm:w-[19rem] shrink-0">` (accommodating ~25 characters inside `<InputText>` alongside the search icon `<Button>`) sit on the **same horizontal row** at desktop/tablet widths (`>= 640px`, verified in Chromium at `1440×900` with `|createBtn.top - searchGroup.top| <= 6px`), while wrapping cleanly at `390×844` with zero horizontal page overflow.
- Row「详情」button:
  - Remove `text` from the PrimeVue `<Button label="详情" ... />` in `UserList.vue` so it renders as a standard default filled PrimeVue `<Button class="h-9 shrink-0" />` matching the sibling action buttons (`h-9`), preserving `aria-label`, `aria-haspopup="dialog"`, keyboard focus restoration on close, and zero delete button.

### 1.2 `UserIPWhitelist.vue` (Item 12)
- Toolbar (`form[aria-label="IP 规则工具栏"]`):
  - Use `mb-4 flex min-w-0 flex-wrap md:flex-nowrap items-center gap-2` with:
    1. `<InputGroup class="w-full sm:w-[19rem] shrink-0">` (~25-char search input + search icon button);
    2. `<Select class="w-28 shrink-0" ... />` (status filter);
    3. `<Button v-if="mayWrite" label="新增IP规则" icon="pi pi-plus" class="shrink-0" ... />`;
    4. `<Button label="刷新" icon="pi pi-refresh" severity="secondary" class="shrink-0" ... />`.
  - At `1440×900`, all 4 toolbar controls share one horizontal row (`top` delta `<= 6px`); at `390×844`, they wrap cleanly with zero page-level horizontal overflow.

## 2. PrimeVue `DatePicker` & Legacy 3-Mode `UserGenerate` (Items 10 & 11 / Q3)

### 2.1 PrimeVue `<DatePicker>` with Raw-Input Validation in `BulkUserSettings.vue` & `UserImport.vue` (Item 10 / `PLAN57-PC-独审-01`)
- Replace `<InputText type="date" / "datetime-local">` in `BulkUserSettings.vue` with PrimeVue `<DatePicker>`:
  - `entry === 'import'`: `dateFormat="yy/mm/dd"`, `showIcon`, `iconDisplay="input"`, `showButtonBar`, initializing to `defaultBulkExpiry('import').date` (local midnight 4 calendar years ahead, preserving existing leap-day/DST clamping).
  - `entry === 'generate'`: `dateFormat="yy/mm/dd"`, `showTime`, `hourFormat="24"`, `showIcon`, `iconDisplay="input"`, initializing to `defaultBulkExpiry('generate').date` (next local day same hour:minute, seconds/ms `0`).
- **Separated Raw Text & Model Validation (Preventing Silent Fallback to Stale Valid Defaults)**:
  - Because PrimeVue's `BaseDatePicker` enables `manualInput = true` and leaves `modelValue` unchanged when typed text fails to parse (while still firing native `input`), `BulkUserSettings.vue` MUST track the input element's raw text separately from `pickerModel` (listening to both native `input`/`blur` on the picker input and `update:modelValue`/`date-select`/`clear-click`), validating via strict local-field round-trip parsing (`parseBulkPickerText(rawText, entry)` reusing `manualBulkExpiry` / `readLocalMinute` for `YYYY/MM/DD` or `YYYY/MM/DD HH:mm`):
    1. **Invalid, incomplete, nonexistent calendar date (e.g. `2100/02/29`), or manually entered DST spring-forward nonexistent local minute**: immediately set `expiry = null` and `expiryInvalid = true`, blocking preview and submission until corrected (NEVER falling back to the previously valid default `Date` and NEVER treating malformed text as `长期有效`).
    2. **Explicit empty/clear (`""` or clear action)**: in `import` mode sets `expiry = null`, `expiryInvalid = false` (`长期有效`); in `generate` mode sets `expiry = null`, `expiryInvalid = true` (blocking save until a valid datetime is chosen).
    3. **Valid selection or valid manual input**: normalizes to local `00:00:00.000` (`import`) or zero seconds/ms (`generate`), updates `pickerModel` and `expiry`, sets `expiryInvalid = false`; repeated DST fall-back times resolve deterministically to the earlier occurrence.
- Remove the verbose `<p>{{ summary }}</p>` timezone string (`2030-12-23 00:00 Asia/Shanghai (UTC+08:00)`) from the main toolbar of `BulkUserSettings.vue`.
  - Retain the DST adjustment notice ONLY when `adjusted === true` (`已顺延至首个有效分钟`).
  - Retain `expiryLabel(expiry, zone)` inside `UserImport.vue`'s confirmation `<Dialog>` so operators confirm the exact resolved local time and timezone matching the submitted UTC instant, and retrying a confirmed draft preserves its resolved instant.
- In `UserImport.vue` (`FileUpload #header`), arrange the file buttons (`选择文件`, `解析文件`, `清空文件`) and `BulkUserSettings` cleanly in a compact horizontal flex-wrap bar matching legacy `UserImport.vue`.

### 2.2 `UserGenerate.vue` — 100% Legacy Layout, 3 Options Only & Anti-Confusion Default-Password Notice (Item 11 / Q3)
- Remove `CUSTOM_UNIFORM`（「统一自定义」）from `generatorModeOptions` in `frontend/src/features/admin/bulkUserSettings.ts`:
  - `generatorModeOptions` contains **EXACTLY 3 entries** matching legacy `UserGenerate.vue`:
    1. `{ value: 'RANDOM_ALPHANUMERIC_10', label: '随机生成' }`
    2. `{ value: 'OWNER_DEFAULT', label: '默认密码' }`
    3. `{ value: 'MANUAL_PER_ROW', label: '手动输入' }`
  - `workbookModeOptions` (used by `UserImport.vue` spreadsheet import) retains its existing 3 workbook modes (`RANDOM_ALPHANUMERIC_10`, `OWNER_DEFAULT`, `CUSTOM_UNIFORM`).
  - In `UserImport.vue`, `UserGenerate` never receives or switches to `CUSTOM_UNIFORM`; switching into `generate` resets `mode = 'RANDOM_ALPHANUMERIC_10'`.
- Match legacy `Distributed-OnlineJudge-Vue-main/src/admin/components/user/UserGenerate.vue` layout 1:1 while preserving all Rhenium zero-secret & confirmation security invariants:
  1. **Title**: `批量账号生成器` (`text-xl lg:text-2xl font-semibold mb-4 lg:mb-6`).
  2. **Top 3-Column Equal-Height Input Grid** (`grid grid-cols-1 lg:grid-cols-3 gap-3 lg:gap-4 mb-6`):
     - Col 1: `<label for="generate-usernames">用户名</label>` + `<Textarea rows="10" placeholder="每行一个用户名" />`.
     - Col 2: Header row (`flex justify-between items-center px-1`) with `<span id="generate-user-mode-label">密码设置</span>` + compact `<Select class="w-36 text-sm" ... />` (3 options only), followed ALWAYS by `<Textarea rows="10" ... />` so all 3 columns share identical height and vertical rhythm:
       - Disabled when `mode !== 'MANUAL_PER_ROW'`, with `modelValue` strictly empty `""` (ZERO password secret, Base64, or fake password in DOM value);
       - Non-confusing contextual placeholders:
         - `RANDOM_ALPHANUMERIC_10`: `"提交时由浏览器为每位用户安全随机生成 10 位初始密码（此处无需输入）"`
         - `OWNER_DEFAULT`: `"提交后由服务端按受限默认初始密码配置生效（非本段提示文字，首次登录强制改密；此处无需输入）"`
         - `MANUAL_PER_ROW`: `"每行输入对应用户的初始密码（仅用于本次提交，预览与导出不显示明文）"`
       - In `OWNER_DEFAULT` mode, also render a concise accessible helper line (`role="note"`) clarifying「提示：此处仅说明模式，并非实际密码；服务端将使用受限默认初始密码并要求首次登录改密」, ensuring admins never mistake placeholder copy for a literal password while maintaining zero secrets in browser artifacts.
     - Col 3: `<label for="generate-nicknames">昵称</label>` + `<Textarea rows="10" placeholder="每行对应昵称" />`.
  3. **Middle Inline Controls** (`flex flex-wrap items-center gap-3 mt-2 mb-6`):
     - `过期时间` + PrimeVue `<DatePicker dateFormat="yy/mm/dd" showTime hourFormat="24" />` (from `BulkUserSettings`) + `恢复默认到期` subtle text button;
     - `首次登录需要修改密码` + PrimeVue `<ToggleButton onLabel="是" offLabel="否" onIcon="pi pi-check" offIcon="pi pi-times" />` (locked `是` when `mode === 'OWNER_DEFAULT'`).
  4. **Bottom Result Area** (`border-t pt-4 lg:pt-6`):
     - Header row: `生成结果 · 共 {{ displayed.length }} 个账号` on left; 3 compact buttons on right (`复制JSON` `severity="info"`, `导出数据` `severity="secondary"`, `保存用户` `severity="success"`).
     - 2-column grid (`grid lg:grid-cols-2 gap-4`):
       - Left: `DataTable` (`序号`, `用户名`, `昵称`, non-secret `密码方式` label — ZERO plaintext passwords in preview!).
       - Right: JSON `<pre class="h-[480px] ...">` with top-right copy icon button showing ONLY non-secret metadata (`username`, `nickname`, `passwordModeLabel` — ZERO plaintext passwords!).
     - `复制JSON` and `导出数据` remain disabled until server creation is confirmed, exporting only confirmed non-secret metadata; confirmed random batches continue to use `BulkUserResult`'s separate double-confirmed sensitive Excel export; manual passwords remain in the isolated transient map and are cleared on submit, failure, unknown outcome, cancel, mode switch, route leave, `pagehide`, or session change.

## 3. Compact Colorful Admin Dashboard Redesign (Item 19)

### 3.1 Removing「本地日」and「上次收到」While Preserving Independent Stale & Retry (`PLAN57-PC-独审-02`)
- `DashboardView.vue`: remove the `本地日 {{ calendar.day }} · {{ utcOffset(calendar.offset) }}` subtitle from the header. Keep internal `calendar` tracking in `useAdminDashboard()` for API `tz_offset_mins` and day-rollover refreshes without rendering it in the header.
- `MonitorStatus.vue`: remove the `上次收到 <time>...</time>` line completely while retaining `state.receivedAt` internally for freshness/stale calculation. Render `数据已陈旧` (`v-if="state.stale"`) **independently** of `state.error` (never gating `state.stale` on `!state.error`, because `monitorResource.ts` sets both `stale = true` and `error` when a refresh fails after prior data!). Render `正在加载<label>…` only when `state.loading && state.receivedAt === undefined && !state.error`, and `重试<label>` whenever `state.error` is present. Omit the outer status wrapper completely when healthy (`!(state.loading && state.receivedAt === undefined && !state.error) && !state.stale && !state.error`) so healthy cards have zero empty shell height.

### 3.2 Balanced 3-Row Colorful PrimeVue + PrimeIcons + ECharts Composition
- Maintain full admin container width (`w-full min-w-0`), dark/light theme parity, modular `echarts/core` (zero full `echarts` import), accessible keyboard-navigable tabular view toggles, and `monitor:view` permission clearing + chart disposal.
- **Header**: Single compact row with `<i class="pi pi-objects-column text-primary" />` + `管理仪表盘` on left and `刷新仪表盘` button on right.
- **Row 1 — 4 Equal-Height Colorful Core Metric Cards (`grid min-w-0 gap-4 sm:grid-cols-2 xl:grid-cols-4 items-stretch`, `DashboardSummary.vue`)**:
  - Card 1 (**判题队列**, `pi pi-inbox text-blue-500`): `待取消息` (`Tag severity="warn"`), `卡住提交` (interactive clickable PrimeVue `<Button>` opening stuck-submission dialog with `Enter`/`Space` + `Escape` focus restore), `判题机在线` (`pi pi-check-circle text-green-500` + `online/total` or `未配置探测` / `不可用`).
  - Card 2 (**站点规模**, `pi pi-users text-emerald-500`): compact key-value metrics for `账户总数`, `题目总数 / 公开题目`, and `累计提交 / 累计通过` — integrating all 5 site-scale counters directly into Row 1 and eliminating the orphan collapsed `<details>站点规模</details>` card!
  - Card 3 (**今日提交**, `pi pi-chart-line text-indigo-500`): large tabular `今日提交`, emerald `今日通过`, and derived `AC 率` (`today_accepted / today_submissions` formatted as `XX.X%`, `0.0%` when `today_submissions === 0`, `不可用` when missing or `!currentDay`).
  - Card 4 (**运行态势**, `pi pi-shield text-orange-500`): `进行中比赛` (`Tag severity="info"`), `未解决错误` (`Tag` `danger` when `> 0` else `success`), and quick `#monitor-errors` anchor link.
- **Row 2 — Compact Charts & Operational Health (`DashboardTrends.vue`, `DashboardContests.vue`, `DashboardHealth.vue`)**:
  - **Row 2A (`grid min-w-0 gap-4 lg:grid-cols-2 items-stretch`)**:
    - Left: **近 24 小时提交趋势** (`pi pi-chart-line text-blue-500`, modular ECharts line chart with fixed compact height `h-56`, accessible tabular toggle).
    - Right: **今日提交分布** (`pi pi-chart-pie text-purple-500`, compact verdict & language modular ECharts charts with matched height `h-56` and accessible tabular toggles, avoiding vertical height mismatch between Left and Right cards).
  - **Row 2B (`grid min-w-0 gap-4 lg:grid-cols-3 items-stretch`)**:
    - Left (1/3): **活跃比赛** (`pi pi-trophy text-amber-500`, internal vertical scroll container `max-h-64 overflow-y-auto` so active contests never stretch the row vertically).
    - Right (2/3): **系统健康** (`pi pi-server text-teal-500`, colorful service tiles with PrimeIcons + status `Tag` severities + compact metric rows in a balanced responsive grid).
- **Row 3 — Fixed-Height Internal-Scroll Logs Capped at 50 Items (`grid min-w-0 gap-4 lg:grid-cols-3 items-stretch`, `DashboardLogs.vue`)**:
  - Left (2/3, `#monitor-errors`): **错误日志** (`pi pi-exclamation-triangle text-red-500`, badge `最近 50 条`), fixed internal vertical scroll viewport (`h-[380px] overflow-y-auto pr-1`), strictly capped via `(errors ?? []).slice(0, 50)` (matching `listMonitorErrors({ size: 50 })`), compact rows with severity `Tag`, service/level, truncated message, timestamp, and `查看详情` button opening `DashboardDiagnostics`.
  - Right (1/3): **重要操作** (`pi pi-history text-sky-500`, `Tag severity="info" value="最近 50 条"`), fixed internal vertical scroll viewport (`h-[380px] overflow-y-auto pr-1`), strictly capped via `(operations ?? []).slice(0, 50)` (matching `listOperationLogs({ size: 50 })`), PrimeVue `Timeline` with color-coded action `Tag` (`success`/`info`/`warn`/`danger`), summary, actor, and timestamp.
  - Because both Row 3 scroll containers have identical fixed `380px` viewport height, the dashboard stays compact and balanced with zero page-stretching even at the 50-item maximum, while exposing native internal vertical scrollbars (`scrollHeight > clientHeight` verified in Chromium).

## 4. Compatibility, Rollback & Verification Plan

- **Zero Backend/Contract Risk**: Part C touches only frontend admin components and tests; zero API, schema, or auth changes.
- **Rollback**: Revert the single Block C1 local commit cleanly with zero database or backend impact.
- **Separated Human Gates**:
  - Gate `C0.0` (before Block C1): Owner explicitly reviews & approves this `PLAN_APPROVED` OpenSpec package.
  - Final Delivery / Push Gate (after Block C1 `FINAL_APPROVED` and OpenSpec archive): separate Owner approval before `git push` or production rollout of the complete Item #57 commit series.
- **Verification**:
  - Vitest (targeted + full reporting only pre-existing `App.test.ts:128,152`), `pnpm run check`, `pnpm exec tsc --noEmit`, `pnpm run build`, `make openspec-check`, all modified/new files `<= 500` lines.
  - Focused Headless Chromium matrix (`390×844` & `1440×900` Light/Dark, `/tmp/rhenium-part-c-browser/`) verifying:
    1. `UserList`: `+ 创建` & search `InputGroup` same horizontal row at `1440px`, search input ~25-char width, solid default PrimeVue「详情」button matching sibling action height;
    2. `UserImport`: PrimeVue `<DatePicker>` rendered inside upload header, zero `Asia/Shanghai (UTC+08:00)` string in main toolbar, resolved timezone still shown in confirmation dialog;
    3. `UserGenerate`: legacy 3-column equal-height `rows="10"` grid, exact 3 password modes (`随机生成` / `默认密码` / `手动输入`, no `统一自定义`), clear anti-confusion `OWNER_DEFAULT` placeholder & note with empty textarea value and zero secret in DOM/preview, bottom 2-column `DataTable` + `h-[480px]` JSON `<pre>`;
    4. `UserIPWhitelist`: search `InputGroup` (~25-char), status `Select`, `新增IP规则`, and `刷新` on one horizontal row at `1440px`, clean wrap at `390px`;
    5. `DashboardView`: zero「本地日」and zero「上次收到」strings, colorful 4-card Row 1 + balanced Row 2 ECharts/Contests/Health + Row 3 fixed-height (`380px`) internal-scroll Error Logs & Important Operations (tested with 55-item fixtures asserting **exact first 50 unique IDs** rendered, zero 51st item, scrolling to bottom of each actual scroll container reaches the 50th item and opens its error detail dialog, `scrollHeight > clientHeight`, and `< 50` fixtures preserve all items) with zero horizontal page overflow and zero page errors.
