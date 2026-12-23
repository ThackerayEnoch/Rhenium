## MODIFIED Requirements

### Requirement: Public problem catalog and detail enforce visibility with explicit 403 on hidden problems
`GET /api/problems`, `/problems/{id}`, and `/problems/{id}/statistics` MUST run in `authenticated`. Without `problem:view:all`, callers see only `visibility = 1`, and ANY problem whose `visibility != 1` MUST return HTTP 403 `ErrorCode::ProblemHidden`. `/problems/{id}` MUST include `creator_username` and `creator_nickname` (loaded outside the 900s static cache) alongside `is_solved` and verdict counts (`wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`).

#### Scenario: Authenticated caller lists problems in ascending order with solved status and verdict counts
- **WHEN** an authenticated standard `user` requests `GET /api/problems`
- **THEN** the API returns visible (`visibility = 1`) problems ordered by `id ASC` with `is_solved` reflecting `user_solved_problem.is_solved`, `user_status` resolved per caller outside shared caches in the same snapshot, and `wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count` sourced from `problem_statistics`

#### Scenario: Caller user_status prioritizes AC and maps latest non-AC submission across all submissions
- **WHEN** an authenticated caller lists `GET /api/problems` having (a) no submissions on P1, (b) an earlier `Accepted` followed by `WrongAnswer` or `Pending` on P2, (c) latest submission `CompileError` on P3 (including from a contest), and (d) an earlier `WrongAnswer` followed by latest `Pending` or `SystemError` on P4 without any `Accepted`
- **THEN** `user_status` is `null` for P1, `"AC"` for P2, `"CE"` for P3, and `"RE"` for P4

#### Scenario: Unauthorized caller requests a hidden problem detail
- **WHEN** an authenticated standard `user` requests `GET /api/problems/{id}` for a problem with `visibility = 2` (or any non-`1` visibility)
- **THEN** the API returns HTTP 403 with `ErrorCode::ProblemHidden` and does not cache the 403 as a subject-independent `NotFound`

#### Scenario: Privileged viewer accesses hidden problem detail
- **WHEN** a caller holding `problem:view:all` (or `sysadmin`) requests `GET /api/problems/{id}` for a hidden problem
- **THEN** the API returns HTTP 200 combining the locked shared static detail with fresh `creator_username`/`creator_nickname`, caller `is_solved`, and verdict counts (`wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`), excluding `compile_command`

## ADDED Requirements

### Requirement: Problem submission statistics endpoint uses 30-second distributed-lock caching with visibility enforcement
`GET /api/problems/{id}/statistics` MUST run in `authenticated`, enforce authoritative visibility and `problem:view:all` checks on BOTH normal `AuthzContext` (`Ok(Some(_))`) and explicit `Ok(None)` fallback paths (failing closed without caching 403/404) BEFORE touching shared cache, and load `{ problem_id, submission_count, ac_count, wa_count, tle_count, mle_count, re_count, ce_count }` through `CacheClient::get_or_load_locked` (`SharedCacheFamily::ProblemStatistics`, 30s TTL).

#### Scenario: Authorized caller fetches 30-second cached problem statistics while hidden problems stay protected
- **WHEN** a privileged viewer warms `GET /api/problems/{id}/statistics` for a hidden problem and a standard user subsequently requests it on either the normal `AuthzContext` path or the `Ok(None)` fallback path, and a public problem transitions to hidden while its 30-second statistics cache is hot
- **THEN** the public problem returns HTTP 200 with 6-verdict counts loaded under the 30-second distributed lock (zero counts when `problem_statistics` has no row yet)
- **AND** the hidden problem and newly hidden problem both return HTTP 403 `ErrorCode::ProblemHidden` without poisoning the shared cache, a missing problem returns HTTP 404 `ErrorCode::ProblemNotFound`, and an anonymous caller returns HTTP 401 `ErrorCode::AuthUnauthorized`

### Requirement: Classic navigation bar and problem detail present ordered metadata, author, and closable 30s statistics
`AppTopBar.vue` MUST place「排行榜」after「反馈」and before「管理」. `ProblemStatement.vue` MUST omit testcase mode, render tags in exact order `题目ID / 时间限制 / 空间限制 / 判题模式 / 类型: ACM` preserving colors, show `出题人` in top-right stats, and render a closable 6-verdict statistics card (without problem title) below tags polled every 30s while visible.

#### Scenario: Classic problem detail orders metadata tags, shows author, and toggles 30s statistics polling
- **WHEN** a user opens a problem detail page in Classic UI
- **THEN** the metadata row omits testcase mode and renders `题目ID`, `时间限制`, `空间限制`, `判题模式`, and `类型: ACM` in order with unchanged tag colors, and the top-right card displays `出题人` (`creator_nickname || creator_username || '—'`)
- **AND** the right sidebar displays the 6-verdict statistics card (without problem title) below tags polling every 30s; clicking close hides the card and stops polling, reopening resumes polling, and route switch or unmount clears timers and discards stale responses

#### Scenario: Classic top navigation bar positions Ranklist after Feedback and before Admin
- **WHEN** `AppTopBar.vue` renders navigation items for an authenticated user
- **THEN** the item order is `首页`, `题目`, `评测`, `比赛`, `反馈`, `排行榜`, followed by `管理` (when authorized)
