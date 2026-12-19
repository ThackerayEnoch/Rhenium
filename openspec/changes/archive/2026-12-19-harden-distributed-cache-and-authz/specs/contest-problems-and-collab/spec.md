## MODIFIED Requirements

### Requirement: Contest problem lineup enforces non-empty language intersection and serves contest-scoped overrides
Saving a contest MUST verify non-empty enabled language intersection (`400 ValidationFailed`), bump `contest_meta`/`contest_problem_proj` in-tx, and invalidate `ContestProblemLimits` post-commit. `GET /api/contests/{id}/problems` and `/problems/{seq}` MUST serve authorized viewers via locked static caches with `COALESCE` overrides and intersected languages (`B5-独审-03` list DTO tracked separately), omitting `spj_code`, `compile_command`, and requester fields.

#### Scenario: Hidden problem bound to a running contest is readable by enrolled participants with overridden limits
- **WHEN** an enrolled participant requests `GET /api/contests/{id}/problems/0` during a running contest for a problem with `visibility = 2` and a contest `time_limit_ms` override
- **THEN** the API returns HTTP 200 from the locked contest problem static cache with overridden `time_limit_ms`, intersected enabled languages, and no `spj_code` or `compile_command`

#### Scenario: Updating a bound problem invalidates contest problem projections atomically
- **WHEN** an administrator edits a problem via `PUT /api/admin/problems/{pid}` that is bound in `contest_problem` for contest `C`
- **THEN** the same transaction bumps `problem_display(pid)` and `contest_problem_proj(C)` (plus `contest_rank(C)` on title change) so subsequent contest problem reads serve the updated statement

#### Scenario: Contest creation fails when a problem shares no enabled language with the contest whitelist
- **WHEN** an admin submits `POST /api/admin/contests` where a bound problem's enabled languages do not intersect `language_ids`
- **THEN** the API aborts with HTTP 400 `ErrorCode::ValidationFailed`
