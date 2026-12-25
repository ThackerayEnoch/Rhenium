## MODIFIED Requirements

### Requirement: Submission listing uses cursor pagination with practice and contest isolation
`GET /api/submissions` MUST run in the `authenticated` tier, paginate in `id DESC` order (`size` 10..=50, default 20) without source code or diagnostics, filter strictly by optional `problem_id`, `contest_id`, `user_id`, `mine`, `language_id`, and `status`, include `problem_display_id`, `problem_title`, `username`, `nickname`, and `language_name`, isolate global reads to public practice rows for non-`submission:view:all`, and enforce contest content access.

#### Scenario: Anonymous or standard user lists global submissions without leaking contest or hidden-problem rows
- **WHEN** an authenticated caller lacking `submission:view:all` requests `GET /api/submissions` without `contest_id`
- **THEN** the response contains only `contest_id IS NULL` submissions for public (`visibility = 1`) problems in cursor-paginated `id DESC` order, each carrying `problem_display_id`, `problem_title`, `username`, `nickname`, and `language_name` with no source code field
- **AND** an anonymous caller is rejected with HTTP 401 `AuthUnauthorized` before reaching the handler

#### Scenario: Filtering submissions by problem_id returns only matching problem rows across cursor pages
- **WHEN** an authenticated caller requests `GET /api/submissions?problem_id=2521` or navigates to `/submissions?problem_id=2521` in Classic UI
- **THEN** the API returns strictly submissions where `problem_id = 2521` (never rows from other problems), preserves `problem_id` across cursor pagination and `mine=true` toggles, and rejects non-positive or non-numeric `problem_id` with HTTP 400
- **AND** `StatusIndex.vue` exposes a PrimeVue problem ID filter bar and active filter tag with one-click clear that syncs with `route.query.problem_id` and resets pagination cursor on change

#### Scenario: Disabled migrated language resolves to its language name without being enabled for new submissions
- **WHEN** a historical submission references a `language` row with `is_enabled = FALSE` (such as migrated language `id = 48`) and an authenticated caller requests `GET /api/submissions` or `GET /api/submissions/{id}`
- **THEN** the response returns that language's stored `language.name` in `language_name` (falling back to `language_id::text` only if no `language` row exists) while `GET /api/languages` continues returning only `is_enabled = TRUE` languages

#### Scenario: Filtering by mine=true without an authenticated session fails with 401
- **WHEN** an anonymous client calls `GET /api/submissions?mine=true`
- **THEN** the API rejects the request with HTTP 401 `AuthUnauthorized`
