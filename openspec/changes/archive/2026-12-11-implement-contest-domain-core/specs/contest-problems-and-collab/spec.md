# Contest Problems and Collaborators Specification

## Purpose

Define the three-tier contest administration boundary (`:all`, creator, `contest_collaborator`), contest problem lineup and limit override isolation, language intersection validation, contest announcements, and contest image uploads.

## ADDED Requirements

### Requirement: Three-tier contest staff model separates core configuration from collaborator operational duties
Core contest updates (`PUT /api/admin/contests/{id}`) and collaborator updates (`PUT /api/admin/contests/{id}/collaborators`) MUST require `FullManage` (`contest:update:all`, `sysadmin`, or `creator_id` with `contest:update`). Invited `contest_collaborator` users MAY preview pre-start content and manage participants, announcements, clarifications, and statistics, but MUST receive `403 PermResourceOwnershipRequired` on core or collaborator mutations.

#### Scenario: Invited contest collaborator manages announcements but cannot alter contest schedule
- **WHEN** a user listed in `contest_collaborator` posts a contest announcement and then submits `PUT /api/admin/contests/{id}`
- **THEN** the announcement creation succeeds with `operation_log`, while the core contest update is rejected with HTTP 403 `ErrorCode::PermResourceOwnershipRequired`

### Requirement: Contest problem lineup enforces non-empty language intersection and serves contest-scoped overrides
Saving a contest MUST verify every bound problem shares at least one enabled language between `problem_language` and `contest_language` (`400 ValidationFailed` if empty). `GET /api/contests/{id}/problems` and `/problems/{seq}` MUST serve bound problems (including `visibility = 2`) to authorized contest viewers with `COALESCE` limit overrides and intersected languages, omitting `spj_code` and `compile_command`, and invalidating `ContestProblemLimits` on update.

#### Scenario: Hidden problem bound to a running contest is readable by enrolled participants with overridden limits
- **WHEN** an enrolled participant requests `GET /api/contests/{id}/problems/0` during a running contest for a problem with `visibility = 2` and a contest `time_limit_ms` override
- **THEN** the API returns HTTP 200 with the overridden `time_limit_ms`, intersected enabled languages, and no `spj_code` or `compile_command`

#### Scenario: Contest creation fails when a problem shares no enabled language with the contest whitelist
- **WHEN** an admin submits `POST /api/admin/contests` where a bound problem's enabled languages do not intersect `language_ids`
- **THEN** the API aborts with HTTP 400 `ErrorCode::ValidationFailed`

### Requirement: Contest announcements and contest image uploads enforce staff permissions and audit logging
Contest staff (`FullManage` or `Collaborator`) MUST be able to create, update, and delete `contest_notification` entries (`404 ContestNotificationNotFound` when missing) with transactional `operation_log` writes. `POST /api/admin/uploads/contest` MUST run in `authenticated_uploads`, require `contest:create` or `contest:update` prefix permission, store validated UUID images under `upload/contest/`, and clean orphan files if `operation_log` fails.

#### Scenario: Authorized contest creator uploads a contest description image
- **WHEN** a user with `contest:create` uploads a valid image to `POST /api/admin/uploads/contest`
- **THEN** the file is written under `upload/contest/<uuid>.<ext>`, audited in `operation_log`, and returned as `/api/uploads/contest/<uuid>.<ext>`
