# contest-rank-and-clarifications Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Classic contest scoreboard displays username, nickname, and server-anchored refresh countdown
The Classic contest ranking view MUST display `username` in the username column and `nickname` in the name column, compute refresh cooldown from `cache_expires_at - server_time` (degrading to `0` without `NaN` if timestamps are missing or invalid), disable refresh with `"数据更新倒计时: N秒"` until expiry, and enable it with `"可获取最新数据"` at `0`.

#### Scenario: Classic ranking view gates manual refresh until cache expiry and tolerates missing timestamps
- **WHEN** `RankingComponent.vue` loads a rank response with `cache_expires_at` 4 seconds after `server_time`
- **THEN** the refresh button is disabled showing `"数据更新倒计时: 4秒"` counting down once per second, and transitions to enabled with `"可获取最新数据"` upon reaching `0` while cleaning up timers on unmount
- **AND** when `cache_expires_at` or `server_time` is missing or unparseable, the view shows `"可获取最新数据"` with the refresh button enabled and no `NaN` text
