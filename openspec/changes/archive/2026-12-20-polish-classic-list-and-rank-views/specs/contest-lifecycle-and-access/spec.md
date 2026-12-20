# contest-lifecycle-and-access Spec Delta

## MODIFIED Requirements

### Requirement: Contest hall and overview enforce visibility, private isolation, and dynamic contest phase
`GET /api/contests` and `GET /api/contests/{id}` MUST run in the `authenticated` tier, compute `upcoming`/`running`/`ended` dynamically, and include `creator_username`, `creator_nickname`, `problem_count`, `updated_at`, and the caller's `solved_count` (distinct contest problems accepted during `[start_time, end_time]`). Hidden contests return HTTP 404 to non-staff; uninvited `private` contests stay hidden (`403` on overview); unjoined `protected` overviews omit `description`.

#### Scenario: Uninvited visitor requests a private or hidden contest
- **WHEN** a logged-in user outside `contest_user` and contest staff requests a `private` contest overview or a hidden contest
- **THEN** the hidden contest returns HTTP 404 `ErrorCode::ContestNotFound` and the visible `private` contest returns HTTP 403 `ErrorCode::ContestAccessDenied`

#### Scenario: Anonymous visitor browses contest hall
- **WHEN** an anonymous client requests `GET /api/contests`
- **THEN** the API rejects the request with HTTP 401 `AuthUnauthorized` before reaching the handler

#### Scenario: Authenticated visitor browses contest hall
- **WHEN** an authenticated client requests `GET /api/contests` or `GET /api/contests/{id}`
- **THEN** accessible contests include their dynamic phase, `has_password`, `creator_username`, `creator_nickname`, `problem_count`, `updated_at` (matching `contest.updated_at`), and caller `solved_count`

## ADDED Requirements

### Requirement: Classic contest detail sidebar displays formatted last-updated timestamp
The Classic contest detail page MUST format and display `homework.updated_at` in the "最近更新" row of its metadata sidebar.

#### Scenario: Classic contest detail page renders last-updated timestamp
- **WHEN** `homeworkDetail.vue` renders a contest overview with `updated_at = "2026-12-20T04:00:00Z"`
- **THEN** the "最近更新" field displays the formatted timestamp rather than an empty string
