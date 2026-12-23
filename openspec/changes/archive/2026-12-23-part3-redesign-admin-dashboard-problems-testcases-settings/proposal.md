# Proposal: Part 3 — Admin Dashboard ECharts Redesign, Problem List Polish, Testcase Natural Sort & Reorder, and System Settings Accordion

## Why

Part 3 of Item #54 addresses six high-friction administrative UX and functional gaps (Owner Items 13, 14, 15, 17, 18, 25; confirmed in Owner Q3 and Q6b):
1. **Admin Dashboard width & charting (Item 13 / Q3)**: `DashboardView.vue` caps width at `max-w-[92rem]`, leaving unused whitespace on wide displays, and uses legacy `chart.js/auto` styling. Owner approved full container width and modular, tree-shaken `echarts`.
2. **Admin Problem List toolbar & styling (Items 14–15)**: `ProblemList.vue` retains an invisible `+ 添加远程OJ题目` spacer creating a large gap, lacks a visible text label next to the "only own problems" switch, displays redundant audit hint copy above the table, and uses a darker title link color (`text-blue-700`) inconsistent with Classic's `StatusIndex.vue`.
3. **Testcase natural ordering, batch reorder & UI bugs (Items 17–18)**: ZIP batch upload assigns `sort_order` in ASCII order (`10.in` before `2.in`), multi-file upload uses browser order, and there is no atomic batch reorder API or drag/button reordering UI. Meanwhile `ProblemTestCase.vue` (698 lines) still renders empty OI columns (`分数`/`子任务`), breaks selection contrast with a hardcoded black row background, uses raw `<input type="file">` for single-case file replacement, and references an undefined `actionError` variable left over from toast migration.
4. **System Settings navigation & Accordion consolidation (Item 25 / Q6b)**: System settings are currently split across 4 sidebar entries and narrow single-panel views, and Banner upload still uses a raw `<input type="file">`. Owner approved collapsing the sidebar to one "功能设置" entry displaying all 4 groups inside a PrimeVue 4 Accordion while preserving the 4 legacy deep-link URLs.

## What Changes

- **Block 3A (Backend & Contracts — Item 17)**:
  - Add overflow-safe natural numeric stem comparator (`natural_cmp`) and apply it during `POST /api/admin/problems/{id}/testcases/upload` (both `replace` and `append` modes).
  - Add atomic `PUT /api/admin/problems/{id}/testcases/reorder` accepting a strict full permutation of `case_ids`, locking the problem row `FOR UPDATE`, updating `sort_order = 0..n-1`, incrementing `problem.judge_version` (invalidating `ProblemTestcaseInfo` cache), and recording `operation_log` in one transaction.
  - Register the endpoint in OpenAPI and sync `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`.
- **Block 3B (Admin Frontend — Items 13, 14, 15, 17, 18, 25)**:
  - Install `echarts` (keeping `chart.js` for untouched `ContestStatistics.vue`), expand `DashboardView.vue` to full container width, and rebuild `DashboardChart.vue` with tree-shaken modular ECharts while preserving accessible data-table toggle, dark mode, missing-value gaps, and resize/dispose lifecycle.
  - Polish `ProblemList.vue` (remove dead spacer and audit hint, add visible label for own-problems switch, align title link color with `StatusIndex.vue`).
  - Refactor `ProblemTestCase.vue` into `<= 500`-line components, fix the undefined `actionError` bug, remove empty OI columns, fix selected-row highlight contrast, replace native `<input type="file">` with PrimeVue `FileUpload`, apply natural numeric sorting on multi-file upload, and add drag-and-drop + keyboard Up/Down + one-click natural-sort reordering backed by `PUT /testcases/reorder`.
  - Collapse system settings in `menu.ts` to one "功能设置" entry, convert `SystemSettingsView.vue` and `useSettingsEditor` into a multi-panel PrimeVue 4 `Accordion` with per-group isolated draft/conflict/repair/saving state, preserve all 4 legacy deep-link URLs with auto-expansion, replace `SettingsBanners.vue` raw file input with PrimeVue `FileUpload`, and remove the redundant mobile 4-link disclosure in `BreadcrumbNav.vue`.

## Impact

- **Backend**: `rhenium-problem` testcase service/handlers/DTO/routes, `rhenium-api` OpenAPI registration and contract sync (`95 -> 96` paths, `116 -> 117` operations). No database schema migration required.
- **Frontend**: `frontend/package.json` / `pnpm-lock.yaml` (add `echarts`), admin monitor, problem list, testcase management, system settings, and admin sidebar/breadcrumb modules.
- **Specs**: Updates `problem-testcases`, `classic-admin-dashboard`, `problem-catalog`, and `classic-system-settings`.
