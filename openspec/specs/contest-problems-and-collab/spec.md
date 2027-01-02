# contest-problems-and-collab Specification

## Purpose

Define the three-tier contest administration boundary (`:all`, creator, `contest_collaborator`), contest problem lineup and limit override isolation, language intersection validation, contest announcements, and contest image uploads.

## Requirements

### Requirement: Three-tier contest staff model separates core configuration from collaborator operational duties
Core contest updates (`PUT /api/admin/contests/{id}`) and collaborator updates (`PUT /api/admin/contests/{id}/collaborators`) MUST require `FullManage` (`contest:update:all`, `sysadmin`, or `creator_id` with `contest:update`). Invited `contest_collaborator` users MAY preview pre-start content and manage participants, announcements, clarifications, and statistics, but MUST receive `403 PermResourceOwnershipRequired` on core or collaborator mutations.

#### Scenario: Invited contest collaborator manages announcements but cannot alter contest schedule
- **WHEN** a user listed in `contest_collaborator` posts a contest announcement and then submits `PUT /api/admin/contests/{id}`
- **THEN** the announcement creation succeeds with `operation_log`, while the core contest update is rejected with HTTP 403 `ErrorCode::PermResourceOwnershipRequired`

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

### Requirement: Contest announcements and contest image uploads enforce staff permissions and audit logging
Contest staff (`FullManage` or `Collaborator`) MUST be able to create, update, and delete `contest_notification` entries (`404 ContestNotificationNotFound` when missing) with transactional `operation_log` writes. `POST /api/admin/uploads/contest` MUST run in `authenticated_uploads`, require `contest:create` or `contest:update` prefix permission, store validated UUID images under `upload/contest/`, and clean orphan files if `operation_log` fails.

#### Scenario: Authorized contest creator uploads a contest description image
- **WHEN** a user with `contest:create` uploads a valid image to `POST /api/admin/uploads/contest`
- **THEN** the file is written under `upload/contest/<uuid>.<ext>`, audited in `operation_log`, and returned as `/api/uploads/contest/<uuid>.<ext>`

### Requirement: Classic contest problem list renders 6-color attempt status tags
The Classic contest problem list MUST render `ContestProblemDto.user_status` using the shared 6-color attempt Tag palette (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow) and render no Tag when `user_status` is `null`.

#### Scenario: Classic contest problem list renders per-problem user status
- **WHEN** `ProblemsComponent.vue` renders contest problems with `user_status` values `"AC"`, `"MLE"`, and `null`
- **THEN** it displays a green `AC` Tag, a black `MLE` Tag, and no Tag respectively

### Requirement: Classic contest problem selection prioritizes the title and preserves lineup state
The two Classic problem-selection dialogs MUST omit the difficulty column and prioritize title width. Where displayed, problem IDs, sequence and time, memory and stack controls MUST use compact columns with readable labels and values. Search, pagination, cross-page selection, ordering and blank-limit inheritance MUST remain available.

#### Scenario: Authorized editor selects and configures problems across pages
- **WHEN** an editor opens the lineup and picker dialogs, filters results and selects problems on multiple pages
- **THEN** both dialogs omit difficulty, titles receive the main text width, and numeric controls remain usable on desktop and narrow viewports
- **AND** selections and overrides persist, blank limits inherit original values, and the picker uses the public or administrative catalog only as permitted by the existing problem permission

#### Scenario: Reopening the problem picker starts from the current lineup
- **WHEN** an editor confirms an initial selection and later reopens the picker
- **THEN** the current lineup is preselected across searches and pages, and confirming another selection retains the order and limits of retained problems, appends new problems and applies explicit deselection
- **AND** dismissing the inner picker without confirming leaves the lineup unchanged

### Requirement: Classic contest form groups rank visibility and collaborators under advanced settings
The Classic contest create, copy, and edit forms MUST initially collapse「隐藏管理人员」,「开放测试点判题详情」(`open_case_result`, defaulting to `false` on fresh create and hydrated on edit/copy), and「协助用户」under advanced settings for `canEditCore` editors. The form MUST retain changes across collapse, submit `open_case_result` only on net local edits (preserving the latest server value otherwise alongside unmanaged `code_share`), and reveal feedback on failure.

#### Scenario: Authorized editor changes advanced values and saves while collapsed
- **WHEN** authorized staff open a fresh create form (where `open_case_result` defaults to `false`), expand advanced settings, toggle `hide_admin_in_rank` or `open_case_result` or resolve and select collaborators, and then collapse the section before saving
- **THEN** their draft values are preserved across collapse and `POST /api/admin/contests` receives the saved values (including `open_case_result: true` when enabled, or `open_case_result: false` when left untouched)
- **AND** reopening the form for an existing contest leaves advanced settings initially collapsed while hydrating the confirmed `hide_admin_in_rank`, `open_case_result`, and collaborator values

#### Scenario: Edit form preserves concurrent open_case_result flips unless explicitly changed
- **WHEN** a core editor loads an existing contest (`open_case_result = true`, later flipped on the server to `false`; or loaded `false`, later flipped on the server to `true`) and edits only another core field (such as title) without a net change to `open_case_result` (untouched or toggled then reverted) before saving
- **THEN** `PUT /api/admin/contests/{id}` sends the latest server `open_case_result` returned by the pre-update read (and preserves `latest.code_share`), syncs the form switch, `detail`, and baseline after confirmation so expanding advanced settings shows that latest value and a second Save sends no redundant core `PUT`
- **AND** when the editor explicitly makes a net change to `open_case_result` (e.g. `false` → `true` alone), `PUT /api/admin/contests/{id}` sends the editor's value while preserving `latest.code_share`, retains the draft without advancing baselines on failure, and skips core `PUT` altogether on roster-only saves with unchanged core fields

#### Scenario: Copy form hydrates source open_case_result and allows overriding before create
- **WHEN** staff with `contest:create` copy an existing contest whose `open_case_result` is `true`
- **THEN** advanced settings remain initially collapsed with `open_case_result` hydrated to `true`, and saving sends `true` (or `false` if staff toggle it off before saving) in `POST /api/admin/contests`

#### Scenario: Non-core staff and advanced errors receive the appropriate controls
- **WHEN** a roster-only collaborator (`canManage && !canEditCore`) opens edit, or a core editor's collaborator update is rejected
- **THEN** roster-only staff never see advanced settings (including `open_case_result`) and still see only permitted roster actions, or the core editor sees the advanced error while retaining the draft and confirmation of any earlier successful edits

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
