# submission-lifecycle Specification

## Purpose

Defines source-code submission ingestion, per-user rate limiting, practice and contest eligibility checks, cursor-paginated submission queries, and field-level visibility rules (`code_share`, `open_case_result`, and lightweight status polling).

## Requirements

### Requirement: Authenticated users submit code to accessible practice and contest problems with rate limiting
`POST /api/submissions` MUST validate non-whitespace NUL-free source code within `1..=65536` UTF-8 bytes (`400 SubmissionCodeTooLong` above 65536), enforce per-user cooldown and per-minute rate limits (`429 RateLimitExceeded`, exempting `sysadmin`), verify problem/contest access, language eligibility, and at least one enabled `problem_case` (`404 ProblemTestcaseMissing`), persist `Pending`, update `JudgePendingQueue` and `JudgeStatusCache`, and confirm-publish `InternalJudgeTask`.

#### Scenario: Reject oversized code or rate-limited submissions before inserting rows
- **WHEN** an authenticated non-`sysadmin` user submits code exceeding 65536 UTF-8 bytes or violates the configured cooldown/per-minute limit
- **THEN** the API returns HTTP 400 `SubmissionCodeTooLong` or HTTP 429 `RateLimitExceeded` respectively without inserting a `submission` row or publishing a judge task

#### Scenario: Contest submission enforces enrollment, phase, and language intersection with effective limit overrides
- **WHEN** a user submits to a contest problem
- **THEN** non-staff callers must be enrolled in `contest_user` during `running` phase while contest staff may test-submit during `upcoming` or `running`
- **AND** the language must belong to the enabled `problem_language ∩ contest_language` intersection and the published task carries `COALESCE(contest_problem.*, problem.*)` limits

#### Scenario: Queue or broker publish failure marks the submission as SubmittedFailed
- **WHEN** Redis pending-queue tracking or RabbitMQ confirmed publish fails after the `submission` row is committed
- **THEN** the API CAS-updates that submission to `SubmittedFailed (10)`, removes it from `JudgePendingQueue`, records an API `SystemErrorRecord`, and returns HTTP 503 `ServiceUnavailable`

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

### Requirement: Submission detail and lightweight status endpoints enforce code_share and open_case_result gates
`GET /api/submissions/{id}` MUST enforce problem or contest access, disclose `code` only to the author, `submission:view:all`, or when effective `code_share` is true, disclose `submission_case` rows only to `submission:view:all` or when effective `open_case_result` is true, and disclose `error_message` only to the author or `submission:view:all`. `GET /api/submissions/{id}/status` MUST return only lightweight progress (`completed_cases`, `passed_cases`, `total_cases`) and `queue_ahead`.

#### Scenario: Author cannot view per-case breakdown when open_case_result is disabled
- **WHEN** a submission's author lacking `submission:view:all` fetches `GET /api/submissions/{id}` and effective `open_case_result` is false
- **THEN** the response includes the author's `code` and `error_message` while omitting `cases` (`None`) and setting `can_view_cases = false`

#### Scenario: Lightweight status poll returns bounded progress and queue_ahead without source code
- **WHEN** an authorized caller polls `GET /api/submissions/{id}/status` for a `Pending` (normal submit or rejudge) or `Judging` submission on Redis hit, Redis miss, or legacy cached JSON lacking `completed_cases`
- **THEN** a `Pending` cache hit returns `completed_cases = 0, passed_cases = 0, total_cases = N` with `queue_ahead`, a Redis cache miss returns `completed_cases = null` without fabricating counts, and a legacy Redis entry returns `completed_cases = null` with its existing `passed_cases` and `total_cases` without source code or diagnostic text

### Requirement: Classic submission views display user nickname and lossless language name
The Classic submission list MUST display `nickname` (falling back to `username` when empty) in the user column, and Classic UI language displays MUST format `C++ 11` as `C++`, `C++ 11 With O2` as `C++ With O2`, `C 11` as `C`, and `C 11 With O2` as `C With O2` across editor, submission, admin, and monitor views while preferring lossless `language_name` over enabled-language lookup and defaulting the submission editor to `C++` (`C++ 11`) when available.

#### Scenario: Classic submission list and detail views render nickname and disabled historical language name
- **WHEN** `StatusIndex.vue` and `StatusDetail.vue` render submissions with `nickname = "Alice"`, `language_name = "C++ 11"`, `language_name = "C 11"`, or disabled historical `language_name = "C++ 11 (Legacy)"`
- **THEN** `StatusIndex.vue` displays `"Alice"` in the user column
- **AND** both views display `"C++"` for `"C++ 11"`, `"C"` for `"C 11"`, `"C++ With O2"` for `"C++ 11 With O2"`, `"C With O2"` for `"C 11 With O2"`, and `"C++ 11 (Legacy)"` verbatim for unmapped historical names

#### Scenario: Classic submission editor defaults to C++ and admin SPJ selector preserves canonical language name
- **WHEN** a user opens the code editor on a problem supporting `C++ 11` and `C++ 17`, or an admin selects `C++` as the SPJ checker language
- **THEN** the code editor displays `"C++"` / `"C"` labels and defaults to `C++ 11` (`C++`), falling back to `C++ 17` and then the first available language
- **AND** the admin SPJ selector displays `"C++"` / `"C++ With O2"` labels while submitting the canonical backend names `"C++ 11"` / `"C++ 11 With O2"`

### Requirement: Classic submission views display relative timestamps in Chinese units
Classic submission list and detail views MUST format relative ages using Chinese units (`N分钟前` under 60 minutes, `N小时前` under 24 hours, `N天前` at or above 24 hours) without English abbreviations such as `5h前`.

#### Scenario: Submission submitted 5 hours ago renders in Chinese
- **WHEN** `formatTimeAgo` formats a submission timestamp 5 hours before the current time
- **THEN** it returns `"5小时前"` instead of `"5h前"`
- **AND** timestamps 5 minutes ago and 2 days ago return `"5分钟前"` and `"2天前"` respectively

### Requirement: The submission policy gates new practice and contest submissions

`POST /api/submissions` MUST enforce the global submission policy before consuming a rate-limit allowance, storing submissions, updating progress or pending indexes, or publishing judge tasks. Existing reads, queue processing and authorized administrative rejudge continue under existing rules.

The existing rate-limit and submission creation requirements apply after admission.

#### Scenario: A submission is rejected during closure while an admitted task completes
- **WHEN** an otherwise entitled user sends a valid practice or contest submission while new submissions are closed and another accepted task is in flight
- **THEN** the new request returns 403 `FeatureDisabled` without business side effects
- **AND** the earlier submission can advance to a terminal result and be read according to existing access rules

### Requirement: Classic submission list prefixes display ID and judge result dialog displays testcase progress
`StatusIndex.vue` MUST render each problem cell in one column as `<displayId> <title>` separated by a single space (falling back to internal ID when `problem_display_id` is absent, or contest sequence label inside a contest), and render a centered PrimeVue + Tailwind empty-state panel with an icon when no submissions match. `ProblemSubmission.vue`'s judge dialog MUST display live testcase progress (`completed_cases` / `total_cases`, falling back to `passed_cases`).

#### Scenario: Status list displays display ID before problem title and judge dialog shows executed case count
- **WHEN** `StatusIndex.vue` renders a practice submission with `problem_display_id = "P1000"` and `problem_title = "Hello World"`, and `ProblemSubmission.vue` polls a `Judging` status with `completed_cases = 3`, `passed_cases = 2`, `total_cases = 10`
- **THEN** `StatusIndex.vue` renders `"P1000 Hello World"` in the problem column
- **AND** the judge result dialog displays that 3 of 10 testcases have run (`已运行 3 / 10 个测试点`) while polling

#### Scenario: Empty contest or practice submission list renders styled centered empty state
- **WHEN** `StatusIndex.vue` finishes loading with zero matching submissions inside a contest or practice view
- **THEN** the table `#empty` slot renders a centered PrimeVue + Tailwind empty-state panel containing an icon, clear title, and contextual guidance rather than a bare single text line

### Requirement: Code submission dialog header displays problem badge and title
`ProblemSubmission.vue` MUST render the problem badge alongside the truncated problem title (with full-title hover tooltip) next to `代码提交` whenever `title` is supplied, while continuing to render `题目 #<id>` cleanly for callers omitting `title` and `display_id`.

#### Scenario: Code submission dialog header displays problem badge and title for practice and contest problems
- **WHEN** a user opens the code submission dialog on a practice problem (`id = 2522`, `title = "两数之和"`) or a contest problem (`id = 2522`, `display_id = "A"`, `title = "两数之和"`)
- **THEN** the dialog header renders `代码提交`, the problem badge (`题目 #2522` or `题目 A`), and the problem title (`两数之和`, truncated cleanly with full-title tooltip)
- **AND** callers omitting `title` and `display_id` continue rendering `题目 #<id>` without error
