## 1. Database Migration & Baseline

- [x] 1.1 Add `db/migrations/0005_problem_id_start_1000.sql` setting `problem.id` sequence next value to `GREATEST(1000, COALESCE((SELECT MAX(id) + 1 FROM problem), 1000))` and register it in `backend/apps/rhenium-api/tests/live_e2e.rs`.

## 2. Backend DTOs, Queries & Global Login Wall

- [x] 2.1 Update `rhenium-problem` (`dto.rs`, `catalog.rs`, `mod.rs`, `service.rs`) to sort by `p.id ASC` on both `/api/problems` and `/api/admin/problems`, and return `is_solved`, `wa_count`, `tle_count`, `mle_count`, `re_count` on `ProblemListItemDto` and `ProblemDetailDto`.
- [x] 2.2 Update `rhenium-submission` (`query/dto.rs`, `query/list.rs`, `query/detail.rs`) to return `problem_title` and `username` on `SubmissionListItemDto` (and flattened `SubmissionDetailDto`).
- [x] 2.3 Update `rhenium-contest` (`contest/dto.rs`, `contest/catalog.rs`, `contest/views.rs`) to return `creator_username`, `creator_nickname`, `problem_count`, and `solved_count` on `ContestListItemDto` (and flattened `ContestOverviewDto` / `AdminContestDetailDto`).
- [x] 2.4 Enforce the global login wall in `backend/apps/rhenium-api/src/main.rs` (only `/health` and `/api/auth/{login,register,logout}` remain in `public`; all other routes including `/api-docs/openapi.json` move to `authenticated`, `optional_auth: None`) and update `utoipa::path` `security(("bearer_auth" = []), ("cookie_auth" = []))` on all 21 moved operations across `rhenium-user`, `rhenium-problem`, `rhenium-contest`, and `rhenium-submission`.

## 3. Frontend Route Guard, Contracts & Verification

- [x] 3.1 Update Vue Router guard (`frontend/src/app/routes.ts`, `frontend/src/themes/classic/registry.ts`, and logout navigation in `frontend/src/themes/classic/layout/AppTopBar.vue` if needed) so unauthenticated users are redirected to `/login` on all non-guest routes (including `/`).
- [x] 3.2 Run `make sync-contracts` to regenerate `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`, and update backend/frontend tests (`openapi.rs`, `router_tests.rs`, `live_e2e.rs`, `App.test.ts`, etc.).
- [x] 3.3 Pass offline checks (`make fmt-check`, `CARGO_NET_OFFLINE=true cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings`, `CARGO_NET_OFFLINE=true make check`, `make openspec-check`).
