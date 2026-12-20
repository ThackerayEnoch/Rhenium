# contest-lifecycle-and-access Specification

## Purpose

Define public contest hall visibility, three-mode enrollment (`public`, `protected`, `private`), pre-start and post-end content guards, permanent no-delete rules, user identifier resolution, and participant roster management.

## Requirements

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

### Requirement: Contest enrollment enforces access modes, Argon2id passwords, and pre-start or post-end content access
`POST /api/contests/{id}/join` MUST reject ended contests (`403 ContestEnded`), `private` contests (`403 ContestRegisterClosed`), wrong `protected` passwords (`403 ContestPasswordInvalid` via Argon2id), and duplicate joins (`409 ContestAlreadyRegistered`). Non-staff requests before `start_time` MUST return `403 ContestNotStarted`; ended `public` contests allow open read-only review while `protected` and `private` stay `contest_user`-only.

#### Scenario: Participant joins a protected contest and attempts pre-start problem access
- **WHEN** an authenticated user joins an upcoming `protected` contest with the valid password and requests `GET /api/contests/{id}/problems` before `start_time`
- **THEN** `join` succeeds by inserting `contest_user`, and the pre-start problem request is rejected with HTTP 403 `ErrorCode::ContestNotStarted`

#### Scenario: Visitor reviews an ended public contest vs an ended protected contest
- **WHEN** an unjoined visitor requests `GET /api/contests/{id}/problems` or `/rank` after `end_time`
- **THEN** the `public` contest returns HTTP 200 read-only data whereas the `protected` contest rejects access with HTTP 401 or HTTP 403 `ErrorCode::ContestAccessDenied`

### Requirement: Admin contest lifecycle prohibits deletion and supports identifier resolution and roster management
Admin contest endpoints MUST support listing, inspecting, creating (`contest:create`), and updating (`FullManage` only) contests without any contest deletion endpoint (`DELETE /api/admin/contests/{id}` unmounted). Staff MUST be able to resolve `usernames`/`student_nos` via `POST /api/admin/contests/users/resolve` and add or remove `contest_user` participants (`FullManage` or `Collaborator`) with `operation_log` audit records.

#### Scenario: Attempting to delete a contest is rejected at router level
- **WHEN** any caller (including `sysadmin`) sends `DELETE /api/admin/contests/{id}`
- **THEN** no delete handler exists and the router returns HTTP 405 Method Not Allowed

### Requirement: Classic contest detail sidebar displays formatted last-updated timestamp
The Classic contest detail page MUST format and display `homework.updated_at` in the "最近更新" row of its metadata sidebar.

#### Scenario: Classic contest detail page renders last-updated timestamp
- **WHEN** `homeworkDetail.vue` renders a contest overview with `updated_at = "2026-12-20T04:00:00Z"`
- **THEN** the "最近更新" field displays the formatted timestamp rather than an empty string
