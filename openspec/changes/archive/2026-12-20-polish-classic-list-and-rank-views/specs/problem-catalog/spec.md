# problem-catalog Spec Delta

## MODIFIED Requirements

### Requirement: Public problem catalog and detail enforce visibility with explicit 403 on hidden problems
`GET /api/problems` and `/problems/{id}` MUST run in `authenticated`; `/api/problems` and `/api/admin/problems` MUST order by `problem.id ASC` and include `is_solved`, `user_status`, `wa_count`, `tle_count`, `mle_count`, `re_count`, and `ce_count` (`ce_count` also in `/problems/{id}`). Without `problem:view:all`, callers see only `visibility = 1` (`403 ProblemHidden`). `/problems/{id}` loads static body via `get_or_load_locked` and merges caller `is_solved`/stats.

#### Scenario: Authenticated caller lists problems in ascending order with solved status and verdict counts
- **WHEN** an authenticated standard `user` requests `GET /api/problems`
- **THEN** the API returns visible (`visibility = 1`) problems ordered by `id ASC` with `is_solved` reflecting `user_solved_problem.is_solved`, `user_status` resolved per caller outside shared caches in the same snapshot, and `wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count` sourced from `problem_statistics`

#### Scenario: Caller user_status prioritizes AC and maps latest non-AC submission across all submissions
- **WHEN** an authenticated caller lists `GET /api/problems` having (a) no submissions on P1, (b) an earlier `Accepted` followed by `WrongAnswer` or `Pending` on P2, (c) latest submission `CompileError` on P3 (including from a contest), and (d) an earlier `WrongAnswer` followed by latest `Pending` or `SystemError` on P4 without any `Accepted`
- **THEN** `user_status` is `null` for P1, `"AC"` for P2, `"CE"` for P3, and `"RE"` for P4

#### Scenario: Unauthorized caller requests a hidden problem detail
- **WHEN** an authenticated standard `user` requests `GET /api/problems/{id}` for a problem with `visibility = 2`
- **THEN** the API returns HTTP 403 with `ErrorCode::ProblemHidden` and does not cache the 403 as a subject-independent `NotFound`

#### Scenario: Privileged viewer accesses hidden problem detail
- **WHEN** a caller holding `problem:view:all` (or `sysadmin`) requests `GET /api/problems/{id}` for a hidden problem
- **THEN** the API returns HTTP 200 combining the locked shared static detail with caller `is_solved` and verdict counts (`wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`), excluding `compile_command`

## ADDED Requirements

### Requirement: Classic problem catalog displays 6-color attempt status tags and 6 readable two-decimal verdict bars
The Classic problem catalog page MUST render `user_status` as a Tag (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow; omitted when `null`) and render all 6 verdict progress bars (`AC`, `WA`, `TLE`, `MLE`, `RE`, `CE` with default track and yellow fill) with two-decimal percentage labels (`0.00%`) centered inside normal-width fills and on an independent track text layer for zero/narrow fills without distorting bar proportions.

#### Scenario: Classic problem list renders user status tag and readable verdict bars across zero, narrow, and full ratios
- **WHEN** the Classic problem list renders rows with mixed `user_status` values (`null`, `AC`, `WA`, `TLE`, `MLE`, `RE`, `CE`) and verdict ratios `0/0`, `0/10`, `1/80`, and `10/10` (including `ce_count > 0`)
- **THEN** unattempted rows render no status Tag, attempted rows render the matching color Tag, and all 6 bars display readable `0.00%`, `0.00%`, `1.25%`, and `100.00%` text without `NaN` while keeping actual filled widths strictly proportional
