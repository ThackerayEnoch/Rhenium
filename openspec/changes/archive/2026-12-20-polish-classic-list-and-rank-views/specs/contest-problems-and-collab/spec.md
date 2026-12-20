# contest-problems-and-collab Spec Delta

## MODIFIED Requirements

### Requirement: Contest problem lineup enforces non-empty language intersection and serves contest-scoped overrides
Saving a contest MUST verify non-empty enabled language intersection (`400 ValidationFailed`), bump `contest_meta`/`contest_problem_proj` in-tx, and invalidate `ContestProblemLimits` post-commit. `GET /api/contests/{id}/problems` and `/problems/{seq}` MUST serve locked static caches with `COALESCE` overrides and intersected languages, keeping requester fields out of shared caches while overlaying caller `progress` and `user_status` on `/problems`.

#### Scenario: Hidden problem bound to a running contest is readable by enrolled participants with overridden limits
- **WHEN** an enrolled participant requests `GET /api/contests/{id}/problems/0` during a running contest for a problem with `visibility = 2` and a contest `time_limit_ms` override
- **THEN** the API returns HTTP 200 from the locked contest problem static cache with overridden `time_limit_ms`, intersected enabled languages, and no `spj_code` or `compile_command`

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

### Requirement: Classic contest problem list renders 6-color attempt status tags
The Classic contest problem list MUST render `ContestProblemDto.user_status` using the shared 6-color attempt Tag palette (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow) and render no Tag when `user_status` is `null`.

#### Scenario: Classic contest problem list renders per-problem user status
- **WHEN** `ProblemsComponent.vue` renders contest problems with `user_status` values `"AC"`, `"MLE"`, and `null`
- **THEN** it displays a green `AC` Tag, a black `MLE` Tag, and no Tag respectively
