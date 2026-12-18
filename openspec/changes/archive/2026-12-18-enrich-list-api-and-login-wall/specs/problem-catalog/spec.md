## MODIFIED Requirements

### Requirement: Public problem catalog and detail enforce visibility with explicit 403 on hidden problems
`GET /api/problems` and `GET /api/problems/{id}` MUST run in the `authenticated` tier. Both `GET /api/problems` and `GET /api/admin/problems` MUST order by `problem.id ASC`, and list/detail responses MUST include `is_solved`, `wa_count`, `tle_count`, `mle_count`, and `re_count`. Callers lacking `problem:view:all` MUST only see `visibility = 1` problems and receive HTTP 403 `ErrorCode::ProblemHidden` on hidden details, never exposing `spj_code` or `compile_command`.

#### Scenario: Authenticated caller lists problems in ascending order with solved status and verdict counts
- **WHEN** an authenticated standard `user` requests `GET /api/problems`
- **THEN** the API returns visible (`visibility = 1`) problems ordered by `id ASC` with `is_solved` reflecting `user_solved_problem.is_solved` and `wa_count`, `tle_count`, `mle_count`, `re_count` sourced from `problem_statistics`

#### Scenario: Unauthorized caller requests a hidden problem detail
- **WHEN** an authenticated standard `user` requests `GET /api/problems/{id}` for a problem with `visibility = 2`
- **THEN** the API returns HTTP 403 with `ErrorCode::ProblemHidden`

#### Scenario: Privileged viewer accesses hidden problem detail
- **WHEN** a caller holding `problem:view:all` (or `sysadmin`) requests `GET /api/problems/{id}` for a hidden problem
- **THEN** the API returns HTTP 200 with the public detail view including `is_solved` and verdict counts and excluding `compile_command`
