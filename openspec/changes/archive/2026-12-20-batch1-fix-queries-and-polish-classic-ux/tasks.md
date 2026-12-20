# Tasks

## Block 1: Backend Query Fixes, Issue `exclude_closed`, SPJ Local Bootstrap & Contract Sync

- [x] 1.1 Flatten `AdminUserListQuery` (`backend/crates/rhenium-user/src/admin/dto.rs`), `OnlineUsersQuery`, and `LoginLogQuery` (`backend/crates/rhenium-user/src/security/dto.rs`), updating their handlers (`admin/mod.rs`, `security/mod.rs`) and service entrypoints (`admin/service.rs:71`, `security/service.rs:48, 127`) to construct `PageQuery` / `CursorPageQuery` without `#[serde(flatten)]` while preserving `#[serde(deny_unknown_fields)]`, defaults, `.validate()` bounds, and OpenAPI params. Add `axum::extract::Query` deserialization + validation tests covering defaults, `cursor`, `is_success=false`, out-of-range pagination values, and unknown query parameter rejection.
- [x] 1.2 Add optional `exclude_closed: Option<bool>` to `IssueListQuery` (`backend/crates/rhenium-user/src/issue/{dto.rs,mod.rs,service.rs}`), filtering `i.status <> 4` when `exclude_closed == Some(true)` (default `false`) in both count and list queries; add backend tests verifying default (`false`), `exclude_closed=true`, and explicit `status=4`.
- [x] 1.3 Harden local SPJ/interactive compile setup (#11):
  - Add shared idempotent `.env` helper `scripts/lib/env-token.sh` wired into `scripts/bootstrap-dev.sh`, `scripts/infra-up.sh`, and `scripts/rhenium.sh`: append a freshly generated per-environment random `JUDGER_INTERNAL_TOKEN` only when the key is absent; replace empty assignments in place; preserve existing non-empty custom values while removing any leading shadowing empty `JUDGER_INTERNAL_TOKEN=` lines; emit a clear warning (without printing any secret value) if an external shell variable sets `JUDGER_INTERNAL_TOKEN` to empty.
  - Document `JUDGER_INTERNAL_TOKEN` in `config/api.example.toml` header comments and log a startup warning in `backend/apps/rhenium-api/src/main.rs` when `judger_internal_token` is `None` (keeping fail-closed HTTP 503 unchanged).
  - Add isolated temp-dir verification covering missing key, empty assignment, existing non-empty custom value, leading-empty-shadowing-custom-value, and idempotent repeat execution (second run leaves file byte-identical), plus real `dotenvy` loading verification confirming API and Judger read the identical non-empty token while unconfigured runtime still returns HTTP 503.
- [x] 1.4 Synchronize OpenAPI and TypeScript contracts via `make sync-contracts` (`contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`) and verify `make verify-contracts` (6/6).

### Block 1 Verification Commands

- `make fmt-check`
- `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`
- `cargo test --manifest-path backend/Cargo.toml --workspace --locked`
- `make verify-contracts`
- Shell syntax loop checking every modified/added script individually:
  `for f in scripts/lib/env-token.sh scripts/bootstrap-dev.sh scripts/infra-up.sh scripts/rhenium.sh; do bash -n "$f" || exit 1; done`
- Isolated temp-dir `.env` helper + `dotenvy` load test covering all 5 cases (missing, empty, custom, leading-empty-shadow, repeat idempotency) and runtime 503 check

## Block 2: Classic Frontend Polish (#1–#5), SPJ Modal Feedback (#11) & Vitest Coverage

- [x] 2.1 Update `frontend/src/themes/classic/pages/problems/ProblemsPage.vue` and `frontend/src/features/problems/catalog.ts`:
  - #1: Match `< 20%` narrow/zero verdict bar centered pill background color to each verdict status (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow with dark contrast text).
  - #2: Make clicking an already-active tag in `selectTag` clear `tag_id` (`undefined`, resetting `page = 1`) and highlight the active tag visually.
- [x] 2.2 Update `frontend/src/themes/classic/pages/submissions/presentation.ts` (#3) so `formatTimeAgo` outputs `${hours}小时前` instead of `${hours}h前` (used by `StatusIndex.vue` and `StatusDetail.vue`).
- [x] 2.3 Add admin contest scoreboard Excel export (#4):
  - Add pure helper `frontend/src/themes/classic/pages/contests/rankExport.ts` using installed `xlsx` and reusing `sequenceLabel`: export from full current scoreboard rows (`rank.rows` across all pages, never re-introducing hidden admins), preserve each row's original 1-based scoreboard rank BEFORE filtering (`solved` / `unsolved` / `all`), format cells without `"null"`, produce header-only sheets on empty filters, and sanitize filenames.
  - Pass `:contest-title="homework.title"` from `homeworkDetail.vue` to `RankingComponent.vue` and render `导出已做名单`, `导出未做名单`, `导出全部名单` buttons in the top-right header when `canManage` is true.
- [x] 2.4 Update `frontend/src/features/issues/catalog.ts` and `frontend/src/themes/classic/pages/issues/IssueReport.vue` (#5) to hide closed issues by default (`exclude_closed: true`) with a `"显示已关闭"` toggle (bypassing `exclude_closed` when status `4 / 已关闭` is explicitly selected).
- [x] 2.5 Update `frontend/src/features/admin/problemEditor.ts` and `frontend/src/themes/classic/pages/admin/problem/ProblemEdit.vue` (#11) so the checker dialog displays explicit inline/toast compile-success feedback ONLY for the active draft's `ok: true` response (never inferred from missing diagnostic), clears prior success feedback immediately when code/language/mode changes, ignores late responses from superseded drafts, and displays failure diagnostics cleanly.
- [x] 2.6 Add/update Vitest unit tests covering:
  - #1 status-colored narrow pills across all 6 verdicts;
  - #2 tag toggle-clear & active visual state;
  - #3 Chinese relative time (`5分钟前` / `5小时前` / `2天前`);
  - #4 `rankExport.ts` & `RankingComponent.vue` admin-only buttons, cross-page full-row export verifying unsolved export's first row retains its original scoreboard rank, hidden admins stay excluded, and empty filter yields header-only sheet;
  - #5 `IssueReport.vue` / `issues/catalog.ts` default hide closed, toggle, and explicit `status=4` bypass;
  - #11 `ProblemEdit.vue` / `problemEditor.ts` SPJ & interactive compile success for current draft, failure diagnostics, clearing success on code/language edit, and ignoring late responses from prior drafts.

### Block 2 Verification Commands

- `make verify-contracts`
- `cd frontend && pnpm run check`
- `cd frontend && pnpm run test <batch1_test_files>` (and report full `pnpm run test` separately noting pre-existing `App.test.ts:128,152` baseline debt)
- `cd frontend && pnpm run build`
- `make openspec-check`

### Known Baseline Debt

- `frontend/src/app/App.test.ts:128,152` has 2 pre-existing login-wall redirect failures from `HEAD` (`64/66` at `HEAD a1ee568c`) and `frontend/e2e/classic.spec.ts` has pre-existing anonymous-route debt; both are out of scope for Batch 1.
