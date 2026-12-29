## MODIFIED Requirements

### Requirement: Real-time ACM scoreboard enforces standard ICPC penalties, contest time window, and admin exclusion
`GET /api/contests/{id}/rank` MUST check access before loading `RedisKey::ContestRank(cid)` (5s TTL + distributed lock) and return `server_time`, `cached_at`, `cache_expires_at`, `username`, and `nickname`. In-window aggregation MUST ignore post-AC and non-penalized verdicts (`CE`/`SE`/`Cancelled`/`SubmittedFailed`/intermediate), floor solve minutes, penalize solved problems only, sort by `solved_count DESC, total_penalty_mins ASC, last_ac_at ASC, user_id ASC`, and honor `hide_admin_in_rank`.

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
- **WHEN** `hide_admin_in_rank` is `true` and a collaborator solves problem A at minute 5 before participant U solves it at minute 12
- **THEN** the collaborator is omitted from the scoreboard and participant U receives `is_first_blood = true`

#### Scenario: Scoreboard response, cache validity, and publish TTL share one absolute deadline
- **WHEN** an authorized caller requests `GET /api/contests/{id}/rank` while `v2_read_enabled` is true and cache publish is delayed before Redis write
- **THEN** each row includes `user_id`, `username`, and `nickname`, and `cache_expires_at` matches the cache envelope `valid_until_ms` and remaining Redis publish TTL so reads before `cache_expires_at` reuse the snapshot and the first refresh after `cache_expires_at` never hits the expired snapshot
- **AND** when `v2_read_enabled` is false, `cache_expires_at` equals `server_time` so refresh is immediately available

#### Scenario: Ordinary terminal judge results coalesce within the 5-second scoreboard cache window
- **WHEN** `v2_read_enabled` is true, Redis and PostgreSQL are healthy, a contest scoreboard is warm under the same contest and epoch tuple, and ordinary contest submissions finish judging without admin rejudge or scoreboard-affecting admin mutations
- **THEN** `contest_rank` epoch is not incremented and concurrent reads across API instances reuse the cached snapshot until `cache_expires_at`, after which distributed locking coalesces recomputation to a single database load observing the new submissions

### Requirement: Classic contest scoreboard displays username, nickname, and server-anchored refresh countdown
The Classic contest ranking view MUST render a full-width scrollable table (freezing `排名`, `用户名`, `姓名`, `总时间`, `AC` at `>= 768px` and unfreezing below `768px`), compute refresh cooldown from `cache_expires_at - server_time` (degrading to `0` without `NaN`), show `"数据更新倒计时: N秒"` / `"可获取最新数据"`, and provide search, scored-attempt filtering, clickable problem headers with `AC / 计分尝试人数`, personal summary, guarded opt-in auto-refresh, and structured error/empty states.

#### Scenario: Classic ranking view gates manual refresh until cache expiry and tolerates missing timestamps
- **WHEN** `RankingComponent.vue` loads a rank response with `cache_expires_at` 4 seconds after `server_time`
- **THEN** the refresh button is disabled showing `"数据更新倒计时: 4秒"` counting down once per second, and transitions to enabled with `"可获取最新数据"` upon reaching `0` while cleaning up timers on unmount
- **AND** when `cache_expires_at` or `server_time` is missing or unparseable, the view shows `"可获取最新数据"` with the refresh button enabled and no `NaN` text

#### Scenario: Opt-in auto-refresh reloads once after a positive countdown expires and resets on contest switch
- **WHEN** a user enables the opt-in auto-refresh toggle (off by default) on a scoreboard with a positive server-anchored cooldown
- **THEN** reaching `0` automatically triggers one scoreboard reload and cleans up timers on unmount
- **AND** switching `contestId` resets auto-refresh to off and cancels previous timers so an old contest timer never triggers a request for the new contest
- **AND** when `cache_expires_at` is missing, invalid, or already at or before `server_time`, auto-refresh does NOT trigger an immediate reload loop

#### Scenario: Scored-attempt counts, search, filter, problem headers, and locate-me preserve original ranks
- **WHEN** a problem has four participants on the scoreboard—zero submissions, CE-only (`is_solved=false, wrong_tries=0`), two WAs (`wrong_tries=2`), and one AC (`is_solved=true`)—and the user searches or selects `仅看有计分记录` (`is_solved || wrong_tries > 0`)
- **THEN** the problem header links to `ContestProblem`, exposes `problem.title` and scored-attempt scope on hover, and displays `1 / 2` (`AC / 计分尝试人数`, deduplicated per participant across the full scoreboard)
- **AND** `仅看有计分记录` filters to the 2 scored participants (WA + AC) while preserving original 1-based full-scoreboard ranks, leaving header counts and full-scoreboard Excel exports unchanged, and resetting pagination to page 1
- **AND** clicking `定位到我` clears active search/filter if needed, navigates to the current user's page, and highlights and scrolls to their row

#### Scenario: Responsive frozen columns preserve narrow-screen access to all problem columns
- **WHEN** the scoreboard renders on a desktop viewport (`>= 768px`) versus a narrow mobile viewport (`375px`) with long nicknames and multiple problems in light or dark mode
- **THEN** desktop freezes the five summary columns with bounded widths and opaque theme backgrounds so scrolled problem cells never bleed through
- **AND** narrow viewports unfreeze summary columns so horizontal scrolling allows viewing and clicking both the first and last problem columns without occlusion

#### Scenario: Error and empty states render clear recovery guidance
- **WHEN** loading the scoreboard fails initially or returns zero matching rows
- **THEN** initial load failure renders an error message alongside a retry button
- **AND** an empty scoreboard renders a styled empty state while an empty search/filter result offers a one-click filter reset
