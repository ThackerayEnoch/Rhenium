# Proposal

## Why

Three administrative list endpoints (`GET /api/admin/users`, `GET /api/admin/online-users`, `GET /api/admin/login-logs`) currently fail with HTTP 400 (`invalid type: string "1", expected u32`) because their Axum `Query` structs use `#[serde(flatten)]` with `serde_urlencoded`, and local SPJ compilation fails with HTTP 503 when legacy `.env` files omit or leave empty `JUDGER_INTERNAL_TOKEN`. At the same time, five high-frequency Classic UI views need targeted usability fixes: status-colored backgrounds on narrow/zero problem verdict bars, toggle-to-clear problem tag filtering, Chinese relative timestamps (`5小时前` instead of `5h前`), admin Excel export of solved/unsolved/all contest scoreboard rows, and hiding closed issues by default.

## What Changes

1. **Fix `Query` deserialization across all 3 affected `rhenium-user` admin endpoints (#18, #24, #25)**
   - Replace `#[serde(flatten)]` pagination fields on `AdminUserListQuery`, `OnlineUsersQuery`, and `LoginLogQuery` with flat optional fields (`page`, `page_size`, `cursor`, `size`) while preserving `#[serde(deny_unknown_fields)]`, defaults, service-layer validation bounds, and OpenAPI parameters.
2. **Harden local SPJ/interactive checker compile configuration & UI feedback (#11)**
   - Preserve fail-closed HTTP 503 when `JUDGER_INTERNAL_TOKEN` is unset.
   - Update local bootstrap/infra scripts (`scripts/bootstrap-dev.sh`, `scripts/infra-up.sh`, `scripts/rhenium.sh` via a shared env helper) to ensure `.env` contains a single effective per-environment random `JUDGER_INTERNAL_TOKEN` shared by both `rhenium-api` and `rhenium-judger` (appending when absent, replacing empty assignments in place, removing shadowing leading empty assignments before a custom non-empty value, warning on empty external env without printing values), document `JUDGER_INTERNAL_TOKEN` in `config/api.example.toml`, emit a startup warning in `rhenium-api` when unset, and show draft-accurate compile-success feedback inside the Classic problem editor checker dialog.
3. **Exclude closed issues by default (#5)**
   - Add optional `exclude_closed: Option<bool>` query parameter (default `false` for API backward compatibility) to `GET /api/issues`.
   - Update Classic `IssueReport.vue` and `features/issues/catalog.ts` to hide closed issues (`status = 4`) by default via `exclude_closed = true` with an explicit `"显示已关闭"` toggle (automatically bypassed when the user explicitly selects status `已关闭`).
4. **Classic problem catalog narrow-bar color matching & tag toggle (#1, #2)**
   - Match the centered percentage pill background color on narrow/zero (`< 20%`) verdict bars in `ProblemsPage.vue` to each verdict's own status color (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow with high-contrast text).
   - Make clicking an already-selected tag in `ProblemsPage.vue` clear the `tag_id` filter and highlight the active tag visually.
5. **Chinese relative timestamps in submission views (#3)**
   - Update `formatTimeAgo` in `themes/classic/pages/submissions/presentation.ts` to render `${hours}小时前` instead of `${hours}h前` (covering both `StatusIndex.vue` and `StatusDetail.vue`).
6. **Admin contest scoreboard Excel export (#4)**
   - For contest managers (`canManage`), render `导出已做名单`, `导出未做名单`, and `导出全部名单` buttons in the top-right header of `RankingComponent.vue`, exporting from the full current scoreboard rows (across all pages, preserving original scoreboard ranks before filtering) via the already-installed `xlsx` library.
7. **Contract synchronization**
   - Regenerate `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` via `make sync-contracts`.

### Out of Scope

- Batch 2–4 items (#6–#10, #12–#17, #19–#23, #26), scheduled in subsequent OpenSpec changes under Item 47.
- Weakening fail-closed `JUDGER_INTERNAL_TOKEN` enforcement in `rhenium-api` or `rhenium-judger`, or expanding `/api/contests/{id}/rank` into a separate raw enrollment-roster export endpoint.
- Modifying pre-existing unrelated frontend test debt (`frontend/src/app/App.test.ts` or `frontend/e2e/classic.spec.ts`).

## Capabilities

### New Capabilities

<!-- None: all changes refine existing domain capabilities. -->

### Modified Capabilities

- `user-admin-management`: Require `GET /api/admin/users` query strings (`page`, `page_size`, `keyword`) to deserialize directly via `axum::extract::Query` without `serde(flatten)` integer failures.
- `user-security-audit`: Require `GET /api/admin/online-users` and `GET /api/admin/login-logs` query strings (`page`, `page_size`, `cursor`, `size`, `is_success`, `username`, `ip`) to deserialize directly via `axum::extract::Query`.
- `issue-tracker`: Add optional `exclude_closed` query filter to `GET /api/issues` and hide closed issues by default in Classic `IssueReport.vue`.
- `problem-catalog`: Match narrow/zero verdict bar percentage pill backgrounds to each verdict color, toggle-clear tag filter on second click, and harden local `JUDGER_INTERNAL_TOKEN` bootstrap/diagnostics & draft-scoped checker modal feedback.
- `submission-lifecycle`: Render Chinese hour relative timestamps (`N小时前`) in Classic submission list and detail views.
- `contest-rank-and-clarifications`: Provide admin-only solved/unsolved/all Excel export over full scoreboard rows with preserved original ranks on Classic `RankingComponent.vue`.

## Impact

- **Backend Rust crates**: `rhenium-user` (`admin/{dto,mod,service}.rs`, `security/{dto,mod,service}.rs`, `issue/{dto,mod,service}.rs`) and `rhenium-api` (`main.rs` startup warning when `JUDGER_INTERNAL_TOKEN` is unset).
- **Config & Scripts**: `config/api.example.toml`, shared `.env` helper under `scripts/lib/`, `scripts/bootstrap-dev.sh`, `scripts/infra-up.sh`, `scripts/rhenium.sh`.
- **Contracts**: `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`.
- **Frontend**: `ProblemsPage.vue`, `features/problems/catalog.ts`, `submissions/presentation.ts`, `RankingComponent.vue`, `rankExport.ts` (new), `homeworkDetail.vue`, `IssueReport.vue`, `features/issues/catalog.ts`, `ProblemEdit.vue`, `features/admin/problemEditor.ts`, plus Vitest unit tests.
