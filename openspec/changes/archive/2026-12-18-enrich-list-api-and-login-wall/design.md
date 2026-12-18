# Design: Enrich List API Responses and Enforce Global Login Wall

## Key Decisions

- **D1 (`problem.id` sequence start)**: `db/migrations/0005_problem_id_start_1000.sql` executes:
  ```sql
  SELECT setval(
      pg_get_serial_sequence('problem', 'id'),
      GREATEST(1000, COALESCE((SELECT MAX(id) + 1 FROM problem), 1000)),
      false
  );
  ```
  This is idempotent and safe on both empty databases (next insert gets `1000`) and migrated databases (next insert gets `MAX(id) + 1` when `>= 1000`). Note: `rhenium-api/tests/live_e2e.rs` migration list must also include `0005_problem_id_start_1000.sql`.
- **D2 (Problem list & detail fields)**:
  - `ORDER BY p.id ASC` in `catalog::list` (shared by `GET /api/problems` and `GET /api/admin/problems`).
  - Pass `actor_id: Option<UserId>` into `catalog::list`, `catalog::list_admin`, `catalog::detail`, `catalog::admin_detail`, and `catalog::list_item`.
  - Join `LEFT JOIN user_solved_problem usp ON usp.user_id = $actor_id AND usp.problem_id = p.id` and select `COALESCE(usp.is_solved, FALSE) AS is_solved`.
  - Select `COALESCE(s.wa_count, 0) AS wa_count`, `COALESCE(s.tle_count, 0) AS tle_count`, `COALESCE(s.mle_count, 0) AS mle_count`, `COALESCE(s.re_count, 0) AS re_count` from existing `problem_statistics`.
- **D3 (Submission list & detail fields)**:
  - Add `problem_title: String` and `username: String` to `SubmissionRow` and `SubmissionListItemDto`.
  - In `list.rs` and `detail.rs`, select `COALESCE(p.title, '') AS problem_title, COALESCE(u.username, '') AS username` using `LEFT JOIN user_account u ON u.id = s.user_id` (existing `LEFT JOIN problem p` is already present).
- **D4 (Contest list & overview fields)**:
  - Add `creator_username: String`, `creator_nickname: String`, `problem_count: i64`, `solved_count: i64` to `ContestListItemDto`.
  - In `catalog.rs` (`LIST_QUERY`) and `views.rs` (`overview_row`), `LEFT JOIN user_account u ON u.id = f.creator_id` (or `c.creator_id`) for `COALESCE(u.username, '') AS creator_username, COALESCE(u.nickname, '') AS creator_nickname`.
  - `problem_count`: `(SELECT COUNT(*) FROM contest_problem cp WHERE cp.contest_id = f.id)`.
  - `solved_count`: `(SELECT COUNT(DISTINCT cp.problem_id) FROM contest_problem cp JOIN submission s ON s.contest_id = cp.contest_id AND s.problem_id = cp.problem_id WHERE cp.contest_id = f.id AND s.user_id = $1 AND s.status = 0 AND s.created_at BETWEEN f.start_time AND f.end_time)`. Matches `rank/service.rs` semantics and uses `idx_submission_contest_rank`.
- **D5 (Global Login Wall)**:
  - Backend `main.rs`: `public` contains only `/health` and `/api/auth` (`login`, `register`, `logout`). All other routes (including `/api-docs/openapi.json`, all former `*_public_routes`, and all former `*_optional_routes`) are mounted inside `authenticated`, with `optional_auth: None`.
  - All 21 moved OpenAPI operations carry `security(("bearer_auth" = []), ("cookie_auth" = []))`. Because `require_auth_middleware` populates `AuthSession` before handlers execute, handlers using `OptionalUser` receive `Some(session)` without needing invasive extractor churn; any unauthenticated call returns HTTP 401 `AuthUnauthorized` before handler execution.
  - Note: Existing `OptionalUser` anonymous-guard branches remain safe defense-in-depth, while OpenAPI and `router_tests.rs` assert strict authentication parity.
  - Frontend: In `frontend/src/app/routes.ts`, redirect any unauthenticated navigation where `!to.meta.guestOnly` (i.e. anything other than `/login` and `/register`) to `{ path: '/login', query: to.fullPath && to.fullPath !== '/' ? { redirect: to.fullPath } : undefined }` (avoiding redirect loops), and mark non-guest pages in `registry.ts` with `requiresAuth: true`. In `App.vue` or `AppTopBar.vue`, ensure logout navigates to `/login` when on a protected route.
  - Note: `frontend/src/themes/classic/pages/auth/{LoginPage,RegisterPage}.vue` only invoke `/api/auth/login` and `/api/auth/register` and do not call `/api/system/config`, so locking `/api/system/config` does not break login or registration.
