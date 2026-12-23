## MODIFIED Requirements

### Requirement: Submission listing uses cursor pagination with practice and contest isolation
`GET /api/submissions` MUST run in the `authenticated` tier, paginate in `id DESC` order (`size` 10..=50, default 20) without source code or diagnostics, include `problem_display_id`, `problem_title`, `username`, `nickname`, and `language_name` on each item (and `SubmissionDetailDto`), restrict non-`submission:view:all` global queries to `contest_id IS NULL AND problem.visibility = 1`, and enforce End-User Contest Content Guard when `contest_id` is supplied.

#### Scenario: Anonymous or standard user lists global submissions without leaking contest or hidden-problem rows
- **WHEN** an authenticated caller lacking `submission:view:all` requests `GET /api/submissions` without `contest_id`
- **THEN** the response contains only `contest_id IS NULL` submissions for public (`visibility = 1`) problems in cursor-paginated `id DESC` order, each carrying `problem_display_id`, `problem_title`, `username`, `nickname`, and `language_name` with no source code field
- **AND** an anonymous caller is rejected with HTTP 401 `AuthUnauthorized` before reaching the handler

#### Scenario: Disabled migrated language resolves to its language name without being enabled for new submissions
- **WHEN** a historical submission references a `language` row with `is_enabled = FALSE` (such as migrated language `id = 48`) and an authenticated caller requests `GET /api/submissions` or `GET /api/submissions/{id}`
- **THEN** the response returns that language's stored `language.name` in `language_name` (falling back to `language_id::text` only if no `language` row exists) while `GET /api/languages` continues returning only `is_enabled = TRUE` languages

#### Scenario: Filtering by mine=true without an authenticated session fails with 401
- **WHEN** an anonymous client calls `GET /api/submissions?mine=true`
- **THEN** the API rejects the request with HTTP 401 `AuthUnauthorized`

### Requirement: Submission detail and lightweight status endpoints enforce code_share and open_case_result gates
`GET /api/submissions/{id}` MUST enforce problem or contest access, disclose `code` only to the author, `submission:view:all`, or when effective `code_share` is true, disclose `submission_case` rows only to `submission:view:all` or when effective `open_case_result` is true, and disclose `error_message` only to the author or `submission:view:all`. `GET /api/submissions/{id}/status` MUST return only lightweight progress (`completed_cases`, `passed_cases`, `total_cases`) and `queue_ahead`.

#### Scenario: Author cannot view per-case breakdown when open_case_result is disabled
- **WHEN** a submission's author lacking `submission:view:all` fetches `GET /api/submissions/{id}` and effective `open_case_result` is false
- **THEN** the response includes the author's `code` and `error_message` while omitting `cases` (`None`) and setting `can_view_cases = false`

#### Scenario: Lightweight status poll returns bounded progress and queue_ahead without source code
- **WHEN** an authorized caller polls `GET /api/submissions/{id}/status` for a `Pending` (normal submit or rejudge) or `Judging` submission on Redis hit, Redis miss, or legacy cached JSON lacking `completed_cases`
- **THEN** a `Pending` cache hit returns `completed_cases = 0, passed_cases = 0, total_cases = N` with `queue_ahead`, a Redis cache miss returns `completed_cases = null` without fabricating counts, and a legacy Redis entry returns `completed_cases = null` with its existing `passed_cases` and `total_cases` without source code or diagnostic text

## ADDED Requirements

### Requirement: Classic submission list prefixes display ID and judge result dialog displays testcase progress
`StatusIndex.vue` MUST render each problem cell in one column as `<displayId> <title>` separated by a single space (falling back to internal ID when `problem_display_id` is absent, or contest sequence label inside a contest). `ProblemSubmission.vue`'s post-submission judge result dialog MUST display live testcase execution progress (`completed_cases` / `total_cases`, falling back to `passed_cases` if `completed_cases` is absent).

#### Scenario: Status list displays display ID before problem title and judge dialog shows executed case count
- **WHEN** `StatusIndex.vue` renders a practice submission with `problem_display_id = "P1000"` and `problem_title = "Hello World"`, and `ProblemSubmission.vue` polls a `Judging` status with `completed_cases = 3`, `passed_cases = 2`, `total_cases = 10`
- **THEN** `StatusIndex.vue` renders `"P1000 Hello World"` in the problem column
- **AND** the judge result dialog displays that 3 of 10 testcases have run (`已运行 3 / 10 个测试点`) while polling
