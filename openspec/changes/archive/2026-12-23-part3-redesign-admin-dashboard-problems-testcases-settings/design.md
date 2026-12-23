# Design: Part 3 — Admin Dashboard ECharts, Problem List Polish, Testcase Natural Sort & Reorder, and System Settings Accordion

## 1. Testcase Natural Numeric Sort & Atomic Batch Reorder (Items 17–18)

### 1.1 Deterministic Natural Comparator (`natural_cmp`)
- **Backend (`backend/crates/rhenium-problem/src/testcase/service.rs`)**:
  - Add `pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering`.
  - Tokenize each input stem into alternating ASCII non-digit slices (`!b.is_ascii_digit()`) and ASCII digit runs (`b.is_ascii_digit()`):
    - If one chunk is digits and the other is non-digits, compare their raw bytes (`a_chunk.cmp(b_chunk)`).
    - If both are non-digits, compare lexicographically (`a_chunk.cmp(b_chunk)`).
    - If both are digit runs, strip leading `'0'`s from both (`trim_start_matches('0')`): compare trimmed byte lengths first (overflow-safe numeric magnitude comparison supporting arbitrarily long digit strings beyond `u128::MAX`), then trimmed bytes lexicographically, then original raw digit-run length (`a_run.len().cmp(&b_run.len())`, so `"1" < "01"`).
    - After consuming chunks, shorter token stream comes first; final fallback `a.cmp(b)` guarantees a strict total order (`Ord`).
  - Examples: `"1" < "2" < "10" < "100"`, `"case_2" < "case_10"`, `"data01" < "data2"`, `"1" < "01"`.
- **Apply in `upload_zip` (`archive_handlers.rs`)**:
  - After `extract_zip`, collect `(stem, input_file, output_file)` pairs and sort with `pairs.sort_by(|a, b| service::natural_cmp(&a.0, &b.0))` before assigning `sort_order = start + offset`.
  - Applies identically to both `mode=replace` (`start = 0`) and `mode=append` (`start = max_existing_sort_order + 1`).
- **Frontend Parity (`frontend/src/features/admin/testcases.ts`)**:
  - Implement the identical `naturalCompare(a: string, b: string): number` helper on testcase stems (`filename.replace(/\.(in|out)$/, '')`) and sort `testcasePairs(files)` before sequential `createTestcase` uploads, and also power the one-click "按名称自然排序" reorder action.

### 1.2 Atomic Batch Reorder Endpoint (`PUT /api/admin/problems/{id}/testcases/reorder`)
- **Route & Authorization (`backend/crates/rhenium-problem/src/testcase/{mod.rs, mutation_handlers.rs, dto.rs}`)**:
  - Mount `.route("/problems/{id}/testcases/reorder", put(reorder))` inside `admin_routes` (protected by `perm::PROBLEM_TESTCASE_MANAGE` prefix middleware; unambiguous with `/{case_id}` just like `/export`).
  - Request DTO:
    ```rust
    #[derive(Debug, Clone, Deserialize, ToSchema)]
    #[serde(deny_unknown_fields)]
    pub struct TestcaseReorderRequest {
        pub case_ids: Vec<i64>,
    }
    ```
  - **Fail-Closed Validation & Transaction**:
    1. Validate `problem_id` (`ProblemId::try_from`) → `404 ProblemNotFound` on invalid ID.
    2. Pre-check `case_ids`: if empty, contains any `id <= 0`, or contains duplicate IDs (`HashSet` len mismatch), return `400 ErrorCode::ProblemTestcaseInvalid` immediately without locking or mutating DB.
    3. Call `crate::problem::cached_owner(&actor, problem_id, true).await?` (same pre-check pattern as `create`/`update`/`remove`).
    4. Begin PG transaction, call `lock_problem(&mut tx, problem_id_val).await?` (`SELECT id FROM problem WHERE id=$1 FOR UPDATE`) and `require_locked_case_owner(&mut tx, problem_id_val, &actor).await?` (handles `cached_owner` returning `None` or revoked permission atomically inside the lock).
    5. Query `SELECT id FROM problem_case WHERE problem_id=$1 ORDER BY sort_order, id` inside the transaction.
    6. **Exact permutation check**: verify `existing_ids.len() == request.case_ids.len()` and every ID in `request.case_ids` exists in `existing_ids` (using `BTreeSet`/`HashSet`). Any missing ID, extra ID, or foreign-problem ID MUST return `400 ErrorCode::ProblemTestcaseInvalid` and roll back WITHOUT bumping `problem.judge_version`, cache epochs, or writing `operation_log`.
    7. Execute single atomic bulk update:
       ```sql
       UPDATE problem_case AS pc
       SET sort_order = ord.pos, updated_at = NOW()
       FROM unnest($2::bigint[], $3::integer[]) AS ord(id, pos)
       WHERE pc.problem_id = $1 AND pc.id = ord.id
       ```
       with `pos = 0..case_ids.len() as i32`.
    8. Call `bump_problem_version(&mut tx, problem_id_val).await?` (increments `problem.judge_version` so `SharedCacheFamily::ProblemTestcaseInfo` immediately invalidates, and bumps `problem_display` epoch).
    9. Record `operation_log` (`UPDATE`, `"problem"`, `Some(problem_id_val)`, `"调整测试点顺序"`, `Some(&json!({"count": rows.len()}))`).
    10. **Prepare response & populate file sizes BEFORE commit**: query `Vec<TestcaseDto>` ordered by `sort_order, id` inside `tx`, and run `populate_file_sizes(&directory, row)` for every row **while still holding the `problem` `FOR UPDATE` lock BEFORE `tx.commit()`**. If any testcase file is missing or metadata stat fails, return the error and roll back `tx` so `sort_order`, `problem.judge_version`, `problem_display` epoch, and `operation_log` remain completely untouched, and committed responses always reflect exact snapshot file sizes. Commit `tx` only after all fallible metadata reads succeed, then return `200 ApiResponse<Vec<TestcaseDto>>`.
  - **Judger Execution Order**: `rhenium-submission/src/submit/task.rs::query_cases` already selects enabled cases `ORDER BY problem_id, sort_order, id` cached under `problem.judge_version`; bumping `judge_version` ensures every subsequent submission and rejudge executes in the exact new order.
  - **OpenAPI & Contracts**: Register `testcase_reorder` (`operation_id = "testcase_reorder"`, `security(("bearer_auth" = []), ("cookie_auth" = []))`) and `TestcaseReorderRequest` in `backend/apps/rhenium-api/src/openapi.rs` (`95 -> 96` paths, `116 -> 117` operations), and run `make sync-contracts && make verify-contracts`.

### 1.3 Testcase Management UI Refactor (`ProblemTestCase.vue`, Item 18)
- **Component Split (`<= 500` lines each)**: Split the 698-line `ProblemTestCase.vue` cleanly into:
  - `ProblemTestCase.vue`: table, toolbar, drag-and-drop & Up/Down/natural-sort reorder controls, selection, delete confirm.
  - `TestcaseEditDialog.vue`: create/edit inline text preview & download dialog.
  - `TestcaseUploadDialog.vue`: normal `.in`/`.out` and ZIP upload dialog (including replace-ZIP confirmation dialog).
  - `TestcaseReplaceDialog.vue`: single-case file replacement dialog using PrimeVue `<FileUpload mode="basic" :auto="false" customUpload ... />` for `.in` and `.out` (showing selected filename + clear button, replacing raw `<input type="file">`).
- **Bugfixes & Visual Polish**:
  - Fix the latent undefined `actionError.value = ''` runtime crash (remove dead `actionError` references; use `useNotify()` TopCenter Toast consistently).
  - Remove the two empty OI columns (`分数`, `子任务`).
  - Replace hardcoded black selected-row CSS (`background-color: black !important; color: white !important`) with accessible theme-aware highlight styling (`background-color: color-mix(in srgb, var(--p-primary-color) 12%, transparent)` / dark-mode readable text, preserving focus visibility).
  - Add drag-and-drop row reordering (`<DataTable :reorderableRows="true" @row-reorder="onRowReorder">` + `<Column rowReorder headerStyle="width: 3rem" />`), accessible row-level "上移" / "下移" icon buttons, and a toolbar "按名称自然排序" button.
- **Problem-ID + Monotonic Generation Guard & Uncertain-Outcome Recovery (`testcases.ts`)**:
  - Maintain a monotonic `listEpoch` / `mutationGen` shared across list fetches (`refresh()`) and reorder writes (`reorder()`), scoped to the active `problemId`:
    - Switching `id` (`A -> B` or `A -> B -> A`) immediately increments `listEpoch`, resets `reorderNeedsRefresh` and per-problem reordering lock, and invalidates all in-flight `GET` and `PUT /reorder` promises from earlier visits so stale responses (success or failure) NEVER overwrite the active problem's rows/selection, show stale toasts, or trigger `refresh()` for the wrong problem.
    - Starting `reorder(caseIds)` captures `{ problemId, epoch = ++listEpoch }` (invalidating any earlier in-flight `GET /testcases` so a slow earlier `GET` resolving after `PUT` cannot regress the new order), sends a single full-permutation `PUT /api/admin/problems/{id}/testcases/reorder`, and blocks concurrent reorder/conflicting mutations while in flight for the current problem.
    - **Success** (only if `id.value === problemId && epoch === listEpoch`): sync authoritative server rows (or trigger one authoritative `refresh()` guarded by `listEpoch`), filter `selected` cleanly against current rows, clear `reorderNeedsRefresh`, and toast `测试点顺序已更新。`.
    - **Definite rejection** (`definiteFailure(reason)`: 4xx excluding 401/408): show error toast, do NOT auto-resend, and trigger authoritative `refresh()` (if still on same `(problemId, epoch)`).
    - **Uncertain outcome** (network error, timeout, 408, 5xx where server may have committed): do **NOT** auto-resend `PUT /reorder` and do **NOT** claim the order was rolled back. Set `reorderNeedsRefresh = true` (disabling drag/Up/Down/natural-sort actions until authoritative refresh succeeds), notify honestly (`排序结果未确认，正在刷新以核对当前顺序。`), and attempt one authoritative `refresh()`: if refresh succeeds, render the server's authoritative order and clear `reorderNeedsRefresh`; if refresh fails, retain `reorderNeedsRefresh = true` and expose an explicit Retry/Refresh action.

---

## 2. Admin Dashboard Full Width & Modular ECharts (Item 13 / Q3)

- **Dependency**: Add `echarts` to `frontend/package.json` (`pnpm add echarts`). Keep existing `chart.js` intact because `ContestStatistics.vue` still imports `chart.js`.
- **Container Width (`DashboardView.vue`)**: Remove `max-w-[92rem] mx-auto` from the outer dashboard container so it spans full admin content width (`flex w-full min-w-0 flex-col gap-4 pb-8 pr-3 pt-2 md:px-4`) without introducing horizontal overflow at 390px or 1440px.
- **Modular Tree-Shaken ECharts (`DashboardChart.vue`)**:
  - Import strictly modular primitives:
    ```ts
    import * as echarts from 'echarts/core';
    import { BarChart, LineChart } from 'echarts/charts';
    import { GridComponent, TooltipComponent } from 'echarts/components';
    import { CanvasRenderer } from 'echarts/renderers';
    echarts.use([LineChart, BarChart, GridComponent, TooltipComponent, CanvasRenderer]);
    ```
  - Build a clean option factory (exportable or testable helper `buildDashboardChartOption`) supporting:
    - `kind === 'line'` (24-hour trend): smooth subtle line with area tint, distinct stroke/dash styles (`solid` / `dashed` / `dotted`) matching the accessible legend below, `connectNulls: false` so missing values render as honest gaps (never substituted with `0`), non-overlapping axis labels (`axisLabel`), integer Y-axis (`minInterval: 1`), interactive axis tooltip.
    - `kind === 'bar'` (verdict / language distribution): horizontal bars (`yAxis.type = 'category'`, `xAxis.type = 'value'`, `minInterval: 1`), rounded outer bar corners, dynamic height `Math.max(140, rows.length * 26 + 40)`, crisp value labels/tooltips.
    - Reactive light/dark colors (`isDarkTheme` / `.app-dark`).
  - Lifecycle: initialize on mounted container div (`ref<HTMLDivElement>`), update via `chart.setOption(option, { notMerge: true })`, observe container width with guarded `ResizeObserver` (`typeof ResizeObserver !== 'undefined'`), dispose immediately when toggling to tabular view, clearing on permission loss, or `onScopeDispose`.
  - Preserve ALL existing accessibility contracts: `显示数据表` / `显示图表` button (`aria-pressed`, `aria-controls`), semantic `<table>` with `caption.sr-only` and `tabular-nums`, and accessible legend list.

---

## 3. Admin Problem List Cleanup (Items 14–15)

- **`frontend/src/themes/classic/pages/admin/problem/ProblemList.vue`**:
  - Add visible clickable label immediately to the right of `<ToggleSwitch inputId="own-problems-switch" ... />`: `<label for="own-problems-switch" class="cursor-pointer select-none text-sm text-surface-700 dark:text-surface-200">只显示自己创建的题目</label>`.
  - Remove the invisible `<span aria-hidden="true" class="hidden lg:block invisible whitespace-nowrap py-2 px-4">+ 添加远程OJ题目</span>` element so the search input sits cleanly next to `+ 创建`.
  - Remove the redundant audit explanation `<p>` (`最近修改者是最后编辑核心配置的人。修改时间是题目记录最近更新的时间，也会随测试点维护更新。`).
  - Update the title `<router-link>` classes from `text-blue-700 ... dark:text-blue-300` to `text-blue-400 hover:text-blue-600 hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 dark:text-blue-400 dark:hover:text-blue-300` (matching Classic `StatusIndex.vue`).

---

## 4. System Settings Single-Entry Accordion (Item 25 / Q6b)

### 4.1 Navigation, Routes & Breadcrumb Compatibility
- **`frontend/src/themes/classic/layout/admin/menu.ts`**:
  - Under `系统设置`, replace the 4 spread `settingsGroups` items with ONE entry:
    `{ label: '功能设置', icon: 'pi pi-sliders-h', page: 'AdminSiteBasics' }`.
  - Update `adminMenuPage(page)` so all 4 legacy page IDs (`AdminSiteBasics`, `AdminHomeBanners`, `AdminRegistrationPolicy`, `AdminFeaturePolicy`) map to `'AdminSiteBasics'`, keeping sidebar active highlighting and breadcrumb trail (`系统设置 > 功能设置`) accurate regardless of which legacy URL was visited.
- **Routes (`frontend/src/app/routes.ts`, `frontend/src/themes/classic/registry.ts`, `frontend/src/features/admin/access.ts`)**:
  - Keep `/admin/system-settings` (redirecting to `AdminSiteBasics`) and all 4 legacy deep-link routes (`/admin/system-settings/site`, `/admin/system-settings/banners`, `/admin/system-settings/registration`, `/admin/system-settings/features`) unchanged and gated by `system_config:view` (write-only callers with only `system_config:update` remain denied).
- **`frontend/src/themes/classic/layout/admin/BreadcrumbNav.vue`**:
  - Remove the redundant mobile `<details>` 4-link "系统设置菜单" disclosure and `@media (max-width: 991px)` CSS rule hiding `/admin/system-settings/` sidebar items, since all 4 groups now live together on the single Accordion page reachable from one sidebar link.

### 4.2 Per-Group Isolated Accordion State (`editor.ts`, `SystemSettingsView.vue`, `SettingsBanners.vue`)
- **`frontend/src/features/admin/systemSettings/editor.ts`**:
  - Evolve `useSettingsEditor()` from single-selected-key state to multi-group map state (`groups[groupKey]`) so all 4 panels operate independently without cross-panel clobbering, while preserving strict **global authorization-generation precedence**:
    - Maintain a global `authGeneration` counter alongside per-group `busyGroups: Record<SettingsKey, boolean>` and initial `loading`.
    - **Authorization / Receipt Precedence**: Any `401`/`403` error, actor/permission change (`actor.user.id`, `canView`, `canEdit`), or **receipt-only save response** (`result.kind === 'receipt'`) MUST immediately increment `authGeneration`, clear ALL `groups` and `busyGroups`, and set `denied = true`. Every async handler (`load`, `save`, `reread`, `upload`) checks `requestAuthGen !== authGeneration` before mutating state or emitting notifications, guaranteeing that if Panel A loses permission (or receives a receipt-only confirmation) while Panel B's upload/save is in flight, Panel B's late response is discarded and can NEVER restore protected configuration data.
    - **Receipt-only confirmation (`result.kind === 'receipt'`)**: Preserve exact existing semantics — clear protected data, set `denied = true`, set `readError = '保存已确认。当前权限无法读取配置详情。'`, emit `notify.success(readError)`, and NEVER classify it as an ordinary failure or fill blank default values.
    - All mutations take explicit `groupKey: SettingsKey`: `updateDraft(groupKey, next)`, `save(groupKey, mode?, revision?)`, `reread(groupKey)`, `upload(groupKey, file, index)`.
    - Compute per-group `differenceFor(groupKey)` and `repairFor(groupKey)` so `409 CONFIG_REVISION_CONFLICT` (including failed reread) and malformed stored-config repair (requiring explicit confirmation with that group's exact revision) stay isolated to the affected group while preserving sibling panels' drafts and revisions.
    - When `load()` runs on initial mount or retry, preserve already-loaded dirty group drafts unless `clear()` was invoked by `authGeneration` invalidation.
- **`frontend/src/themes/classic/pages/admin/settings/SystemSettingsView.vue`**:
  - Use full admin content width (`flex w-full min-w-0 flex-col gap-3 pb-8 pr-3 md:px-4`) with heading `功能设置`.
  - Render all 4 groups in a PrimeVue 4 `<Accordion v-model:value="expandedKeys" multiple>`:
    - Initialize `expandedKeys` from the current route's matching `SettingsKey` (e.g. `/admin/system-settings/banners` → `['home.banners']`, `/admin/system-settings/site` → `['site.basic']`, `/admin/system-settings/registration` → `['auth.policy']`, `/admin/system-settings/features` → `['site.features']`).
    - When `route.name` changes to another settings deep link, ensure its matching `SettingsKey` is included in `expandedKeys` (expanding it without collapsing or discarding unsaved edits in other open panels).
    - Each `AccordionPanel` displays group icon, title, revision/visibility badge (and read-only tag when `!canEdit`), independent form (`SettingsBasics` / `SettingsBanners` / `SettingsPolicy`), independent `SettingsConflict` / `SettingsRepair`, and independent "保存设置" button.
- **`frontend/src/themes/classic/pages/admin/settings/SettingsBanners.vue`**:
  - Replace `<input type="file">` with PrimeVue `<FileUpload mode="basic" :auto="true" customUpload chooseLabel="上传图片" accept="image/png,image/jpeg,image/webp,image/gif" :disabled="!editable || busy" @uploader="..." />` (clearing internal selection after emitting `upload(file, index)` so re-uploading the same filename still triggers).

---

## 5. Focused Real-Browser Visual & Interactive Acceptance Strategy (Block 3B)

- Because layout width, overflow, chart canvas rendering/resizing, selection contrast, and pointer drag-and-drop cannot be proved by Vitest/build alone, Block 3B includes a **small, targeted headless Chromium (Playwright) verification pass** against the built/previewed frontend with deterministic fixture API routes (separate from the 27 pre-existing E2E baseline failures, which remain out of scope):
  - **Viewports & Themes**: `390×844` and `1440×900` × Light and Dark themes (`app-dark`).
  - **Checks & Retained Artifacts** (screenshots + DOM measurements + interaction log in worker report):
    1. `/admin/dashboard`: full container width (no `max-w-[92rem]` cap), `scrollWidth <= clientWidth`, non-zero ECharts `<canvas>` bounds, toggle `显示数据表` → canvas disposed & table readable → toggle `显示图表` → canvas re-rendered, viewport resize, keyboard focus traversal.
    2. `/admin/problems`: clicking `只显示自己创建的题目` label toggles switch, no blank spacer gap or audit hint text, Classic blue title links.
    3. `/admin/problems/:id/testcases`: zero `分数`/`子任务` columns, **real pointer drag-and-drop row reorder** + Up/Down + natural-sort issuing `PUT /testcases/reorder`, selected-row contrast readable in light & dark mode, PrimeVue `FileUpload` inside Replace dialog.
    4. `/admin/system-settings` & all 4 legacy deep links (`/site`, `/banners`, `/registration`, `/features`): single `功能设置` sidebar link, all 4 deep links auto-expand matching Accordion panel and stay reachable at `390×844` without horizontal overflow, PrimeVue `FileUpload` in Banner panel.
  - **Honest Block Rule**: If browser launch is blocked by sandbox/environment constraints, this pass MUST be explicitly reported as `NOT RUN / UNVERIFIED` with exact blocker and an Owner manual verification checklist — NEVER claimed passed from Vitest or build alone.
