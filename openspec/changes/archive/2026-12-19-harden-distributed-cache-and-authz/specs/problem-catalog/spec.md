## MODIFIED Requirements

### Requirement: Public problem catalog and detail enforce visibility with explicit 403 on hidden problems
`GET /api/problems` and `/problems/{id}` MUST run in `authenticated`; `GET /api/problems` and `/api/admin/problems` MUST order by `problem.id ASC` and include `is_solved`, `wa_count`, `tle_count`, `mle_count`, `re_count` in list/detail. Without `problem:view:all`, callers see only `visibility = 1` (`403 ProblemHidden` on hidden details). `/problems/{id}` MUST load its static body via `get_or_load_locked` (omitting `spj_code`/`compile_command`) and merge caller `is_solved`/stats.

#### Scenario: Authenticated caller lists problems in ascending order with solved status and verdict counts
- **WHEN** an authenticated standard `user` requests `GET /api/problems`
- **THEN** the API returns visible (`visibility = 1`) problems ordered by `id ASC` with `is_solved` reflecting `user_solved_problem.is_solved` and `wa_count`, `tle_count`, `mle_count`, `re_count` sourced from `problem_statistics`

#### Scenario: Unauthorized caller requests a hidden problem detail
- **WHEN** an authenticated standard `user` requests `GET /api/problems/{id}` for a problem with `visibility = 2`
- **THEN** the API returns HTTP 403 with `ErrorCode::ProblemHidden` and does not cache the 403 as a subject-independent `NotFound`

#### Scenario: Privileged viewer accesses hidden problem detail
- **WHEN** a caller holding `problem:view:all` (or `sysadmin`) requests `GET /api/problems/{id}` for a hidden problem
- **THEN** the API returns HTTP 200 combining the locked shared static detail with caller `is_solved` and verdict counts (`wa_count`, `tle_count`, `mle_count`, `re_count`), excluding `compile_command`
