# Spec Delta

## MODIFIED Requirements

### Requirement: Real-time ACM scoreboard enforces standard ICPC penalties, contest time window, and admin exclusion
Scoreboard reads MUST check access before using a 5-second distributed-lock cache and return server/cached/expiry timestamps plus row usernames/nicknames. Rank in-window submissions by ICPC rules, ignoring post-AC and non-penalized verdicts, flooring solve minutes, penalizing only solved problems, then ordering by solved count, penalty, exact last-AC time, and user ID. With `hide_admin_in_rank` true, omit creator, collaborators, and users holding any enabled role except `user`.

#### Scenario: Compile error before AC adds zero penalty while WA adds 20 minutes
- **WHEN** a participant submits one `CompileError`, one `WrongAnswer`, and one `Accepted` at minute 15 on problem A
- **THEN** problem A records 1 solved problem with `15 + 20 = 35` penalty minutes (ignoring the `CompileError`)

#### Scenario: Submissions after a participant's first AC do not affect penalty, rank, or First Blood
- **WHEN** a participant solves problem A at minute 10 and later submits `WrongAnswer` and another `Accepted` at minutes 20 and 25 within the contest window
- **THEN** problem A retains the first AC solve time (minute 10) with zero additional penalty, unchanged `last_ac_at`, and unchanged First Blood attribution

#### Scenario: Tied solved count and total penalty rank earlier last-AC timestamp first
- **WHEN** participant A (higher `user_id`) solves P1 at minute 10 with 1 penalized WA (`30` mins) and P2 at minute 20 with 0 WA (`20` mins, total `50` mins, `last_ac_at = +20m`) and later submits a duplicate `Accepted` at minute 45, while participant B (lower `user_id`) solves P1 at minute 10 (0 WA) and P2 at minute 40 (0 WA, total `50` mins, `last_ac_at = +40m`)
- **THEN** participant A ranks ahead of participant B because `last_ac_at` is earlier (`+20m < +40m`) and unaffected by the minute-45 post-AC submission
- **AND** when two participants tie on `solved_count`, `total_penalty_mins`, and floored solve minutes, an earlier exact `last_ac_at` timestamp still ranks first

#### Scenario: Hidden admin first AC does not take First Blood from participants
- **WHEN** `hide_admin_in_rank` is `true` and a user holding an enabled non-`user` role solves problem A at minute 5 before participant U solves it at minute 12
- **THEN** the staff user is omitted from the scoreboard and participant U receives `is_first_blood = true`

#### Scenario: Scoreboard response, cache validity, and publish TTL share one absolute deadline
- **WHEN** an authorized caller requests `GET /api/contests/{id}/rank` while `v2_read_enabled` is true and cache publish is delayed before Redis write
- **THEN** each row includes `user_id`, `username`, and `nickname`, and `cache_expires_at` matches the cache envelope `valid_until_ms` and remaining Redis publish TTL so reads before `cache_expires_at` reuse the snapshot and the first refresh after `cache_expires_at` never hits the expired snapshot
- **AND** when `v2_read_enabled` is false, `cache_expires_at` equals `server_time` so refresh is immediately available

#### Scenario: Ordinary terminal judge results coalesce within the 5-second scoreboard cache window
- **WHEN** `v2_read_enabled` is true, Redis and PostgreSQL are healthy, a contest scoreboard is warm under the same contest and epoch tuple, and ordinary contest submissions finish judging without admin rejudge or scoreboard-affecting admin mutations
- **THEN** `contest_rank` epoch is not incremented and concurrent reads across API instances reuse the cached snapshot until `cache_expires_at`, after which distributed locking coalesces recomputation to a single database load observing the new submissions
