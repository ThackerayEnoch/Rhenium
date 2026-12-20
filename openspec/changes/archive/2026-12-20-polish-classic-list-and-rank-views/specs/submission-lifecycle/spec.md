# submission-lifecycle Spec Delta

## MODIFIED Requirements

### Requirement: Submission listing uses cursor pagination with practice and contest isolation
`GET /api/submissions` MUST run in the `authenticated` tier, paginate in `id DESC` order (`size` 10..=50, default 20) without source code or diagnostics, include `problem_title`, `username`, `nickname`, and `language_name` on each item (and `SubmissionDetailDto`), restrict non-`submission:view:all` global queries to `contest_id IS NULL AND problem.visibility = 1`, and enforce End-User Contest Content Guard when `contest_id` is supplied.

#### Scenario: Anonymous or standard user lists global submissions without leaking contest or hidden-problem rows
- **WHEN** an authenticated caller lacking `submission:view:all` requests `GET /api/submissions` without `contest_id`
- **THEN** the response contains only `contest_id IS NULL` submissions for public (`visibility = 1`) problems in cursor-paginated `id DESC` order, each carrying `problem_title`, `username`, `nickname`, and `language_name` with no source code field
- **AND** an anonymous caller is rejected with HTTP 401 `AuthUnauthorized` before reaching the handler

#### Scenario: Disabled migrated language resolves to its language name without being enabled for new submissions
- **WHEN** a historical submission references a `language` row with `is_enabled = FALSE` (such as migrated language `id = 48`) and an authenticated caller requests `GET /api/submissions` or `GET /api/submissions/{id}`
- **THEN** the response returns that language's stored `language.name` in `language_name` (falling back to `language_id::text` only if no `language` row exists) while `GET /api/languages` continues returning only `is_enabled = TRUE` languages

#### Scenario: Filtering by mine=true without an authenticated session fails with 401
- **WHEN** an anonymous client calls `GET /api/submissions?mine=true`
- **THEN** the API rejects the request with HTTP 401 `AuthUnauthorized`

## ADDED Requirements

### Requirement: Classic submission views display user nickname and lossless language name
The Classic submission list MUST display `nickname` (falling back to `username` when empty) in the user column, and both Classic submission list and detail views MUST prefer `language_name` over client-side enabled-language lookup.

#### Scenario: Classic submission list and detail views render nickname and disabled historical language name
- **WHEN** `StatusIndex.vue` and `StatusDetail.vue` render a submission with `nickname = "Alice"`, `language_id = 48`, and `language_name = "C++ 11 (Legacy)"`
- **THEN** `StatusIndex.vue` displays `"Alice"` in the user column and both `StatusIndex.vue` and `StatusDetail.vue` display `"C++ 11 (Legacy)"` instead of `"48"`
