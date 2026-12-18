## MODIFIED Requirements

### Requirement: Contest hall and overview enforce visibility, private isolation, and dynamic contest phase
`GET /api/contests` and `GET /api/contests/{id}` MUST run in the `authenticated` tier, compute `upcoming`/`running`/`ended` dynamically, and include `creator_username`, `creator_nickname`, `problem_count`, and the caller's `solved_count` (distinct contest problems accepted during `[start_time, end_time]`). Hidden contests return HTTP 404 to non-staff; uninvited `private` contests stay hidden (`403` on overview); unjoined `protected` overviews omit `description`.

#### Scenario: Uninvited visitor requests a private or hidden contest
- **WHEN** a logged-in user outside `contest_user` and contest staff requests a `private` contest overview or a hidden contest
- **THEN** the hidden contest returns HTTP 404 `ErrorCode::ContestNotFound` and the visible `private` contest returns HTTP 403 `ErrorCode::ContestAccessDenied`

#### Scenario: Anonymous visitor browses contest hall
- **WHEN** an anonymous client requests `GET /api/contests`
- **THEN** the API rejects the request with HTTP 401 `AuthUnauthorized` before reaching the handler

#### Scenario: Authenticated visitor browses contest hall
- **WHEN** an authenticated client requests `GET /api/contests`
- **THEN** only visible contests accessible to the caller are listed with their dynamic phase, `has_password`, `creator_username`, `creator_nickname`, `problem_count`, and caller `solved_count`
