## MODIFIED Requirements

### Requirement: Submission listing uses cursor pagination with practice and contest isolation
`GET /api/submissions` MUST run in the `authenticated` tier, paginate in `id DESC` order (`size` 10..=50, default 20) without source code or diagnostics, include `problem_title` and `username` on each item (and `SubmissionDetailDto`), restrict non-`submission:view:all` global queries to `contest_id IS NULL AND problem.visibility = 1`, and enforce End-User Contest Content Guard when `contest_id` is supplied.

#### Scenario: Anonymous or standard user lists global submissions without leaking contest or hidden-problem rows
- **WHEN** an authenticated caller lacking `submission:view:all` requests `GET /api/submissions` without `contest_id`
- **THEN** the response contains only `contest_id IS NULL` submissions for public (`visibility = 1`) problems in cursor-paginated `id DESC` order, each carrying `problem_title` and `username` with no source code field
- **AND** an anonymous caller is rejected with HTTP 401 `AuthUnauthorized` before reaching the handler

#### Scenario: Filtering by mine=true without an authenticated session fails with 401
- **WHEN** an anonymous client calls `GET /api/submissions?mine=true`
- **THEN** the API rejects the request with HTTP 401 `AuthUnauthorized`
