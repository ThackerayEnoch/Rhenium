# contest-rank-and-clarifications Specification

## Purpose

Define the standard ICPC real-time scoreboard calculation, 15-second Singleflight caching, administrative contest statistics, and 1-on-1 clarification threads with unread counters.

## Requirements

### Requirement: Real-time ACM scoreboard enforces standard ICPC penalties, contest time window, and admin exclusion
`GET /api/contests/{id}/rank` MUST check access before loading `RedisKey::ContestRank(cid)` (5s TTL + distributed lock) and return `server_time`, `cached_at`, `cache_expires_at`, `username`, and `nickname`. In-window aggregation MUST ignore post-AC and non-penalized verdicts (`CE`/`SE`/`Cancelled`/`SubmittedFailed`/intermediate), floor solve minutes, penalize solved problems only, sort by `solved_count DESC, total_penalty_mins ASC, last_ac_at ASC`, and honor `hide_admin_in_rank`.

#### Scenario: Compile error before AC adds zero penalty while WA adds 20 minutes
- **WHEN** a participant submits one `CompileError`, one `WrongAnswer`, and one `Accepted` at minute 15 on problem A
- **THEN** problem A records 1 solved problem with `15 + 20 = 35` penalty minutes (ignoring the `CompileError`)

#### Scenario: Submissions after a participant's first AC do not affect penalty, rank, or First Blood
- **WHEN** a participant solves problem A at minute 10 and later submits `WrongAnswer` and another `Accepted` at minutes 20 and 25 within the contest window
- **THEN** problem A retains the first AC solve time (minute 10) with zero additional penalty and unchanged First Blood attribution

#### Scenario: Hidden admin first AC does not take First Blood from participants
- **WHEN** `hide_admin_in_rank` is `true` and a collaborator solves problem A at minute 5 before participant U solves it at minute 12
- **THEN** the collaborator is omitted from the scoreboard and participant U receives `is_first_blood = true`

#### Scenario: Scoreboard response, cache validity, and publish TTL share one absolute deadline
- **WHEN** an authorized caller requests `GET /api/contests/{id}/rank` while `v2_read_enabled` is true and cache publish is delayed before Redis write
- **THEN** each row includes `user_id`, `username`, and `nickname`, and `cache_expires_at` matches the cache envelope `valid_until_ms` and remaining Redis publish TTL so reads before `cache_expires_at` reuse the snapshot and the first refresh after `cache_expires_at` never hits the expired snapshot
- **AND** when `v2_read_enabled` is false, `cache_expires_at` equals `server_time` so refresh is immediately available

#### Scenario: Ordinary terminal judge results coalesce within the 5-second scoreboard cache window
- **WHEN** `v2_read_enabled` is true, Redis and PostgreSQL are healthy, a contest scoreboard is warm under the same contest and epoch tuple, and ordinary contest submissions finish judging without admin rejudge or scoreboard-affecting admin mutations
- **THEN** `contest_rank` epoch is not incremented and concurrent reads across API instances reuse the cached snapshot until `cache_expires_at`, after which distributed locking coalesces recomputation to a single database load observing the new submissions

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

### Requirement: Classic contest scoreboard displays username, nickname, and server-anchored refresh countdown
The Classic contest ranking view MUST display `username` in the username column and `nickname` in the name column, compute refresh cooldown from `cache_expires_at - server_time` (degrading to `0` without `NaN` if timestamps are missing or invalid), disable refresh with `"数据更新倒计时: N秒"` until expiry, and enable it with `"可获取最新数据"` at `0`.

#### Scenario: Classic ranking view gates manual refresh until cache expiry and tolerates missing timestamps
- **WHEN** `RankingComponent.vue` loads a rank response with `cache_expires_at` 4 seconds after `server_time`
- **THEN** the refresh button is disabled showing `"数据更新倒计时: 4秒"` counting down once per second, and transitions to enabled with `"可获取最新数据"` upon reaching `0` while cleaning up timers on unmount
- **AND** when `cache_expires_at` or `server_time` is missing or unparseable, the view shows `"可获取最新数据"` with the refresh button enabled and no `NaN` text

### Requirement: Classic contest scoreboard provides admin-only solved, unsolved, and full Excel export actions
When `canManage` is true, `RankingComponent.vue` MUST render `导出已做名单`, `导出未做名单`, and `导出全部名单` buttons in the top-right header, exporting from the full current scoreboard rows (all pages, keeping hidden admins excluded) while preserving original 1-based scoreboard ranks before filtering (`solved_count > 0`, `solved_count === 0`, or all), reusing `sequenceLabel` for problem columns, and omitting `"null"` text. Non-managers MUST NOT see these buttons.

#### Scenario: Contest manager exports solved, unsolved, and full scoreboard workbooks preserving original ranks
- **WHEN** a manager views a multi-page contest scoreboard with solved (`solved_count > 0`) and unsolved (`solved_count === 0`) rows and triggers solved, unsolved, and full Excel exports
- **THEN** each export covers all scoreboard pages (never re-introducing hidden admins), preserves original scoreboard ranks (so the first unsolved row keeps its original rank), formats unsolved cells without `"null"`, produces a header-only sheet when empty, and hides export buttons from non-managers
