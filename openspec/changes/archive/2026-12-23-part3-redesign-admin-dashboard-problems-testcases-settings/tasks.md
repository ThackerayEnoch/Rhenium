# Tasks: Part 3 — Admin Dashboard ECharts, Problem List Polish, Testcase Natural Sort & Reorder, and System Settings Accordion

## Block 3A: Backend Testcase Natural Sort, Atomic Batch Reorder API & Contract Sync (Item 17)

- [x] **3.1 Add overflow-safe natural numeric stem sort (`natural_cmp`) and apply to ZIP testcase import (Item 17)**
  - `backend/crates/rhenium-problem/src/testcase/service.rs`: implement `pub fn natural_cmp(a: &str, b: &str) -> Ordering` handling arbitrary-length digit runs without integer overflow and guaranteeing a strict total order.
  - `backend/crates/rhenium-problem/src/testcase/archive_handlers.rs`: sort extracted `.in`/`.out` stem pairs using `service::natural_cmp` before assigning `sort_order` in both `mode=replace` and `mode=append`.
  - Unit tests covering `1 < 2 < 10 < 100`, `case_2 < case_10`, `data01 < data2`, `1 < 01`, digit runs exceeding `u128::MAX`, and strict total-order antisymmetry/transitivity.

- [x] **3.2 Add atomic `PUT /api/admin/problems/{id}/testcases/reorder` endpoint, OpenAPI registration & contract sync (Item 17)**
  - `backend/crates/rhenium-problem/src/testcase/{dto.rs, mod.rs, mutation_handlers.rs}`: add `TestcaseReorderRequest { case_ids: Vec<i64> }` (`#[serde(deny_unknown_fields)]`) and `PUT /api/admin/problems/{id}/testcases/reorder` under `admin_routes` (`perm::PROBLEM_TESTCASE_MANAGE`).
  - Enforce fail-closed validation (reject empty, duplicate, non-positive, missing, extra, or foreign-problem IDs with `400 ProblemTestcaseInvalid` without mutating DB or bumping `judge_version`), lock problem `FOR UPDATE`, verify `require_locked_case_owner`, atomically update `sort_order = 0..n-1` via `unnest`, call `bump_problem_version`, record `operation_log` (`UPDATE`, `problem`, `调整测试点顺序`), query ordered `Vec<TestcaseDto>` and run `populate_file_sizes` **inside the lock BEFORE `tx.commit()`** (so missing-file/stat errors roll back DB changes cleanly), then commit and return `200 ApiResponse<Vec<TestcaseDto>>`.
  - `backend/apps/rhenium-api/src/openapi.rs` and OpenAPI count assertions (`openapi/tests.rs`, `router_tests/contest.rs`, `live_e2e/support.rs`): register `testcase_reorder` (`bearer_auth`/`cookie_auth`, `95 -> 96` paths, `116 -> 117` operations).
  - Run `make sync-contracts && make verify-contracts` to update `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`.
  - Real-PG integration tests (with temp testcase dir) verifying:
    - ZIP upload (`replace` & `append`) stores natural order (`1, 2, 10`).
    - `PUT /testcases/reorder` updates `sort_order = 0..n-1` atomically, increments `problem.judge_version` exactly once, bumps `problem_display` epoch, writes 1 `operation_log`, returns exact disk file sizes, and causes subsequent submission testcase loading (`load_cases`) to follow the new `sort_order`.
    - Missing-file rollback: when one `.out` file is missing on disk, `PUT /testcases/reorder` fails AND rolls back so `sort_order`, `problem.judge_version`, `problem_display` cache epoch, and `operation_log` are ALL unchanged.
    - Rejects empty/duplicate/subset/foreign IDs with 400 without bumping `judge_version`, and enforces auth/owner boundaries (`401`/`403`/`404`).

## Block 3B: Admin Dashboard ECharts, Problem List Polish, Testcase Reorder UI & System Settings Accordion (Items 13, 14, 15, 17, 18, 25)

- [x] **3.3 Expand Admin Dashboard to full container width and migrate `DashboardChart.vue` to modular tree-shaken ECharts (Item 13 / Q3)**
  - `frontend/package.json` & `frontend/pnpm-lock.yaml`: install `echarts` (`pnpm add echarts`); keep `chart.js` for untouched `ContestStatistics.vue`.
  - `frontend/src/themes/classic/pages/admin/monitor/DashboardView.vue`: remove `max-w-[92rem] mx-auto` so the dashboard fills full admin container width without overflow at 390px or 1440px.
  - `frontend/src/themes/classic/pages/admin/monitor/DashboardChart.vue`: replace `chart.js/auto` with modular `echarts/core` (`LineChart`, `BarChart`, `GridComponent`, `TooltipComponent`, `CanvasRenderer`), preserving dark/light theme reactivity, missing-value gaps (`null`, never `0`), guarded `ResizeObserver` + `dispose()` lifecycle, and keyboard-accessible `显示数据表`/`显示图表` toggle table.
  - Update `frontend/src/themes/classic/pages/admin/monitor/DashboardTrends.test.ts` (and add width/option/dispose/tabular assertions).

- [x] **3.4 Polish Admin Problem List and refactor Testcase Management with natural sort, drag/button reorder & PrimeVue FileUpload (Items 14, 15, 17, 18)**
  - `frontend/src/themes/classic/pages/admin/problem/ProblemList.vue`: remove invisible `+ 添加远程OJ题目` spacer and audit hint paragraph; add clickable text label `只显示自己创建的题目` beside `<ToggleSwitch>`; align title link color with `StatusIndex.vue` (`text-blue-400 hover:text-blue-600`).
  - `frontend/src/features/admin/{problemApi.ts, testcases.ts}`: add `reorderTestcases(problemId, caseIds)` API call, natural numeric comparator `naturalCompare` matching backend `natural_cmp`, natural sort in `testcasePairs`, problem-ID + monotonic `listEpoch` guard across `refresh()` and `reorder()`/`moveCase()`/`sortNaturally()`, and distinct definite-rejection vs uncertain-outcome (`reorderNeedsRefresh`, no auto-resend, no false rollback claim, retry/refresh recovery) handling.
  - Refactor `ProblemTestCase.vue` (`<= 500` lines each by extracting `TestcaseEditDialog.vue`, `TestcaseUploadDialog.vue`, `TestcaseReplaceDialog.vue`): fix undefined `actionError` runtime bug, remove empty OI columns (`分数`, `子任务`), fix selected-row black-background CSS contrast, replace native `<input type="file">` in Replace dialog with PrimeVue `<FileUpload mode="basic" :auto="false" customUpload />`, and add drag-and-drop row reorder (`reorderableRows` + `@row-reorder`), accessible Up/Down buttons, and one-click "按名称自然排序" button.
  - Vitest tests for `ProblemList.vue` (label, removed spacer/hint, link class) and `ProblemTestCase.vue` / `testcases.ts`:
    - Natural sort parity, PrimeVue FileUpload replace, zero OI columns, no undefined `actionError` crash.
    - Ownership & race-condition matrix: `A -> B` switch during in-flight PUT, `A -> B -> A` stale-generation PUT discard, slow `GET` resolving after `PUT`, stale `PUT` failure after switch, and rapid consecutive drags issuing only one full permutation.
    - Uncertain-outcome recovery: simulate server-committed reorder whose PUT response is lost (network error) — client does NOT auto-resend PUT or claim rollback, refreshes to display server's new order, and when refresh also fails retains disabled reorder actions + visible Retry/Refresh button.

- [x] **3.5 Consolidate System Settings into single sidebar entry and PrimeVue 4 multi-panel Accordion with legacy URL compatibility (Item 25 / Q6b)**
  - `frontend/src/themes/classic/layout/admin/{menu.ts, BreadcrumbNav.vue}`: collapse the 4 settings menu links under `系统设置` into a single `功能设置` item, map all 4 legacy page IDs in `adminMenuPage`, and remove the redundant mobile 4-link disclosure & CSS hide rule in `BreadcrumbNav.vue`.
  - `frontend/src/features/admin/systemSettings/editor.ts`: upgrade `useSettingsEditor()` to manage all 4 groups with isolated per-key drafts, `busyGroups`, conflict (`409` reread/diff/confirm), and repair (`storedIssues`) state PLUS global `authGeneration` precedence (`401`/`403`, actor/permission change, or receipt-only `kind: 'receipt'` immediately clears all protected groups and invalidates all in-flight sibling requests; receipt-only reports saved-but-unreadable confirmation without treating as ordinary failure or writing blank defaults).
  - `frontend/src/themes/classic/pages/admin/settings/{SystemSettingsView.vue, SettingsBanners.vue}`: render all 4 groups inside PrimeVue 4 `<Accordion multiple>` at full admin width, auto-expand the panel matching any visited legacy URL (`/admin/system-settings/{site,banners,registration,features}`), and replace raw `<input type="file">` in `SettingsBanners.vue` with PrimeVue `<FileUpload mode="basic" :auto="true" customUpload />`.
  - Vitest tests covering: single sidebar entry + breadcrumb, deep-link auto-expansion for all 4 URLs, read-only & write-only permission denial, independent per-panel draft/revision preservation when saving another panel, concurrent Panel A save (`403` permission loss) invalidating in-flight late Panel B upload (cannot restore protected state), receipt-only confirmation (`kind: 'receipt'`), `409` reread failure preserving draft without auto-write, malformed-config explicit repair confirmation without disturbing sibling drafts/revisions, and PrimeVue `FileUpload` Banner upload.

## Verification Plan & Known Baseline Debt

- **OpenSpec Gate**: `make openspec-check`
- **Block 3A Gates**:
  - `make fmt-check` & `git diff --check`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`
  - `cargo test --manifest-path backend/Cargo.toml --workspace --locked`
  - Real-PG integration test for ZIP natural order + `PUT /testcases/reorder` (success, missing-file rollback, invalid permutations, auth/owner) + `load_cases` order
  - `make sync-contracts && make verify-contracts`
- **Block 3B Gates**:
  - `git diff --check`
  - `cd frontend && pnpm run check`
  - `cd frontend && pnpm exec tsc --noEmit`
  - `cd frontend && pnpm run test <targeted test files>` and full `cd frontend && pnpm run test`
  - `cd frontend && pnpm run build`
  - Verify all modified/new source files are `<= 500` lines
  - **Focused Real-Browser Visual & Interactive Acceptance (Headless Chromium)**: at `390×844` and `1440×900` × Light & Dark themes (with deterministic fixture API responses, retaining screenshots, bounding/overflow metrics, and interaction logs in worker report):
    - Dashboard full width, `scrollWidth <= clientWidth`, non-zero ECharts canvas, toggle to data table and back, resize, keyboard focus traversal;
    - Problem list clickable `只显示自己创建的题目` switch label, no dead spacer/audit hint, Classic link color;
    - Testcase manager real pointer drag-and-drop reorder + Up/Down + natural sort, zero OI columns, readable selected-row contrast in light/dark mode, PrimeVue `FileUpload` in Replace dialog;
    - System Settings single sidebar entry + all 4 legacy deep links auto-expanding and reachable at `390×844` without horizontal overflow.
    - If environment blocks headless Chromium, MUST mark explicitly as `NOT RUN / UNVERIFIED` with exact blocker and Owner manual verification checklist (never claiming visual pass from Vitest/build alone).
- **Known Baseline Debt**:
  - `frontend/src/app/App.test.ts:128,152`: 2 pre-existing Vitest failures (report honestly, never misclassify as full green).
  - Pre-existing 27 Playwright E2E baseline failures remain out of scope (separate from the focused Part 3 real-browser pass above).
