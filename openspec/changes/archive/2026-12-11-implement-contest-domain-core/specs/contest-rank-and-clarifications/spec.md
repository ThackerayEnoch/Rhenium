# Contest Rank and Clarifications Specification

## Purpose

Define the standard ICPC real-time scoreboard calculation, 15-second Singleflight caching, administrative contest statistics, and 1-on-1 clarification threads with unread counters.

## ADDED Requirements

### Requirement: Real-time ACM scoreboard enforces standard ICPC penalties, contest time window, and admin exclusion
`GET /api/contests/{id}/rank` MUST check contest access before loading `RedisKey::ContestRank(cid)` (15s TTL + Singleflight). Aggregation over in-window submissions MUST ignore `CompileError`, `SystemError`, `Cancelled`, `SubmittedFailed`, and intermediate states from 20-minute penalties, floor solve minutes, penalize solved problems only, sort by `solved_count DESC, total_penalty_mins ASC, last_ac_at ASC`, and honor `hide_admin_in_rank` for ranks and First Blood.

#### Scenario: Compile error before AC adds zero penalty while WA adds 20 minutes
- **WHEN** a participant submits one `CompileError`, one `WrongAnswer`, and one `Accepted` at minute 15 on problem A
- **THEN** problem A records 1 solved problem with `15 + 20 = 35` penalty minutes (ignoring the `CompileError`)

#### Scenario: Hidden admin first AC does not take First Blood from participants
- **WHEN** `hide_admin_in_rank` is `true` and a collaborator solves problem A at minute 5 before participant U solves it at minute 12
- **THEN** the collaborator is omitted from the scoreboard and participant U receives `is_first_blood = true`

### Requirement: Admin contest statistics aggregate in-window submission outcomes per contest problem
`GET /api/admin/contests/{id}/statistics` MUST require `FullManage`, `Collaborator`, or `contest:view:all`, returning contest-window per-problem counts (`submission_count`, `ac_count`, `wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`, `other_count`, `distinct_submitters`) and overall contest participation totals.

#### Scenario: Contest staff inspects per-problem submission distribution
- **WHEN** a contest creator or collaborator requests `GET /api/admin/contests/{id}/statistics`
- **THEN** the API returns aggregated in-window verdict breakdowns for each contest problem in `display_seq` order

### Requirement: Private 1-on-1 clarification threads isolate participants and track unread states
Enrolled participants MUST only create threads or post follow-ups during the `running` phase on open threads (`status != 2`), seeing only their own threads (`404 ClarificationNotFound` otherwise). Contest staff (`FullManage` or `Collaborator`) MAY view all threads, reply (`status = 1`, `last_replied_by`, `user_unread_count + 1`), and update status (`0..=2`). Thread detail reads MUST clear `user_unread_count` for the owner and `admin_unread_count` for staff.

#### Scenario: Participant asks a question and staff reply updates unread counters
- **WHEN** an enrolled participant creates a clarification during a running contest and a collaborator replies
- **THEN** creation sets `admin_unread_count = 1`, staff inspection resets `admin_unread_count = 0`, staff reply sets `status = 1` and increments `user_unread_count = 1`, and participant inspection resets `user_unread_count = 0`

#### Scenario: Participant follow-up after contest end or on closed thread is rejected
- **WHEN** a participant posts a message after `end_time` or when `status == 2`
- **THEN** the API rejects the request with HTTP 403 `ErrorCode::ContestEnded` or HTTP 400 `ErrorCode::BadRequest`
