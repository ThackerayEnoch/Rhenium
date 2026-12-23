## MODIFIED Requirements

### Requirement: Contest problem lineup enforces non-empty language intersection and serves contest-scoped overrides
Saving a contest MUST verify non-empty enabled language intersection (`400 ValidationFailed`), bump `contest_meta`/`contest_problem_proj` in-tx, and invalidate `ContestProblemLimits` post-commit. `GET /api/contests/{id}/problems` and `/problems/{seq}` MUST serve locked static caches with `COALESCE` overrides and intersected languages, exposing `judge_mode` and fresh `creator_username`/`creator_nickname` on `/problems/{seq}` while keeping requester fields out of shared caches.

#### Scenario: Hidden problem bound to a running contest is readable by enrolled participants with overridden limits
- **WHEN** an enrolled participant requests `GET /api/contests/{id}/problems/0` during a running contest for a problem with `visibility = 2` and a contest `time_limit_ms` override
- **THEN** the API returns HTTP 200 from the locked contest problem static cache (`c_pdet_v2`) with overridden `time_limit_ms`, `judge_mode`, fresh `creator_username`/`creator_nickname`, intersected enabled languages, and no `spj_code` or `compile_command`

#### Scenario: Contest problem lineup overlays per-caller in-window user_status without mapping non-6 statuses
- **WHEN** an authenticated caller requests `GET /api/contests/{id}/problems` having (a) an in-window `Accepted` followed by `WrongAnswer` or `Pending` on P1, (b) latest in-window status `TimeLimitExceeded` on P2 without AC, (c) an earlier in-window `WrongAnswer` followed by latest `Pending` or `SystemError` on P3 without AC, and (d) no in-window submissions on P4
- **THEN** `user_status` is `"AC"` for P1, `"TLE"` for P2, `null` for P3, and `null` for P4 (selecting the single latest in-window row before mapping in the same snapshot as `accepted`) while `progress` remains backward-compatible and shared `ContestProblemListStatic` stays requester-free

#### Scenario: Updating a bound problem invalidates contest problem projections atomically
- **WHEN** an administrator edits a problem via `PUT /api/admin/problems/{pid}` that is bound in `contest_problem` for contest `C`
- **THEN** the same transaction bumps `problem_display(pid)` and `contest_problem_proj(C)` (plus `contest_rank(C)` on title change) so subsequent contest problem reads serve the updated statement

#### Scenario: Contest creation fails when a problem shares no enabled language with the contest whitelist
- **WHEN** an admin submits `POST /api/admin/contests` where a bound problem's enabled languages do not intersect `language_ids`
- **THEN** the API aborts with HTTP 400 `ErrorCode::ValidationFailed`

## ADDED Requirements

### Requirement: Contest problem statistics endpoint uses 30-second distributed-lock caching under contest content access rules
`GET /api/contests/{id}/problems/statistics` MUST run in `authenticated`, enforce `ContestPolicy::ContentRead` and `access.content` before touching shared cache, and load per-problem 6-verdict counts (`problem_id`, `display_seq`, `title`, `submission_count`, `ac_count`, `wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`) within `[contest.start_time, contest.end_time]` through `CacheClient::get_or_load_versioned` (`SharedCacheFamily::ContestProblemStatistics`, 30s TTL).

#### Scenario: Enrolled participant reads 30-second cached contest problem statistics while unauthorized callers are rejected
- **WHEN** an enrolled participant requests `GET /api/contests/{id}/problems/statistics` during a running contest
- **THEN** the API returns HTTP 200 with ordered per-problem 6-verdict counts loaded under the 30-second versioned distributed lock (including zero-count lineup problems)
- **AND** an unjoined or pre-start non-staff caller is rejected with HTTP 403 without caching a negative or leaked payload

### Requirement: Classic contest problem tab displays titled 30-second submission statistics below contest info
When `homeworkDetail.vue` displays the `problems` tab, it MUST render a titled 6-verdict submission statistics card directly below the left contest info card (`比赛编号`, `作者`, `总题目数`), synced with the hovered/selected problem in `ProblemsComponent.vue` and polled every 30s ONLY while the `problems` tab is active.

#### Scenario: Switching to and from the contest problems tab starts and stops 30s statistics polling cleanly
- **WHEN** a participant opens the contest `problems` tab, hovers or selects problem B, and then switches to the `ranking` tab or switches contests
- **THEN** the left sidebar shows problem B's title and 6-verdict distribution card below contest info while polling every 30s
- **AND** leaving the `problems` tab or unmounting immediately clears the polling timer and discards stale responses
