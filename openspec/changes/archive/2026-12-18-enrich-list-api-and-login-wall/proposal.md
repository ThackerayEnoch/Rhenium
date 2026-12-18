# Proposal: Enrich List API Responses and Enforce Global Login Wall

## Why

Hands-on verification against `rhenium-api` and the Vue frontend revealed three missing display/sorting behaviors on the main list APIs and an updated access policy from the Owner:

1. `/api/problems` (and `/api/admin/problems`) sorted problems by `id DESC` instead of `id ASC` (leaving `1000`-based migrated IDs off page 1), lacked the current user's solved status (`is_solved`), and returned only `submission_count` and `ac_count` without `wa_count`, `tle_count`, `mle_count`, and `re_count`. Fresh empty databases also started `problem.id` at `1` instead of `1000`.
2. `/api/submissions` (and flattened `SubmissionDetailDto`) omitted `problem_title` and `username`.
3. `/api/contests` (and flattened `ContestOverviewDto` / `AdminContestDetailDto`) omitted `creator_username`, `creator_nickname`, `problem_count`, and the current user's `solved_count`.
4. **Global Login Wall (Owner Decision Q3)**: Unauthenticated visitors must not view any page or business data (including the home page) and must be redirected to `/login`.

## What Changes

- **Database Migration (`0005_problem_id_start_1000.sql`)**: Advance `problem.id`'s identity sequence to `GREATEST(1000, COALESCE((SELECT MAX(id) + 1 FROM problem), 1000))` without modifying existing rows.
- **`rhenium-problem`**:
  - Change default listing order to `ORDER BY p.id ASC` for both `GET /api/problems` and `GET /api/admin/problems`.
  - Add `is_solved: bool`, `wa_count: i32`, `tle_count: i32`, `mle_count: i32`, `re_count: i32` to `ProblemListItemDto` and `ProblemDetailDto` (reusing existing `problem_statistics` columns and `user_solved_problem`).
  - Update `catalog::list`, `catalog::list_admin`, `catalog::list_item`, and `catalog::detail` accordingly.
- **`rhenium-submission`**:
  - Add `problem_title: String` and `username: String` to `SubmissionListItemDto` (automatically flattened into `SubmissionDetailDto`), populated via `LEFT JOIN` + `COALESCE(..., '')` in `list.rs` and `detail.rs`.
- **`rhenium-contest`**:
  - Add `creator_username: String`, `creator_nickname: String`, `problem_count: i64`, and `solved_count: i64` to `ContestListItemDto` (automatically flattened into `ContestOverviewDto` and `AdminContestDetailDto`), populated via `LEFT JOIN user_account` and subqueries over `contest_problem` and `submission` (reusing `idx_submission_contest_rank`, scoped to `contest_id`, `status = 0`, and `created_at BETWEEN start_time AND end_time`).
- **Global Login Wall (`rhenium-api`, domain OpenAPI annotations, `frontend`)**:
  - Backend: Keep only `GET /health`, `POST /api/auth/login`, `POST /api/auth/register`, and `POST /api/auth/logout` in the unauthenticated `public` tier. Move all remaining routes (including `/api-docs/openapi.json`, `/api/system/config`, `/api/notices*`, `/api/tags`, `/api/languages`, `/api/uploads/{category}/{filename}`, `/api/users/rank`, `/api/users/{id}`, and all previously `optional_auth` business routes) into `authenticated` (`optional_auth: None`).
  - OpenAPI: Update `utoipa::path` `security(...)` on all 21 moved API operations to `security(("bearer_auth" = []), ("cookie_auth" = []))`, keeping only the 3 auth endpoints without security requirements.
  - Frontend: Update Vue Router guard (`frontend/src/app/routes.ts` / `registry.ts`) so any unauthenticated navigation to a non-`guestOnly` route redirects to `/login` (and redirect to `/login` upon logout / session loss), updating affected unit tests.
- **Contracts**: Regenerate `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` via `make sync-contracts`.

## Non-Goals

- Adding `ce_count` or `other_count` to problem DTOs (Owner requested only `wa_count`, `tle_count`, `mle_count`, `re_count`).
- Rewriting or removing the `OptionalUser` extractor or `optional_auth_middleware` helpers from `rhenium-auth` (existing unit tests for the 4/5-tier router assembly helper stay intact; only `rhenium-api`'s production wiring sets `optional_auth: None`).
- Modifying existing migrated `problem.id` rows.
