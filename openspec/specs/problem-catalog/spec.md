# problem-catalog Specification

## Purpose

Define public and administrative problem lifecycle APIs, visibility enforcement, active-contest anti-leak locking, static SPJ/interactive validation, atomic `judge_version` management, and problem statement image upload.

## Requirements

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

### Requirement: Admin problem management prohibits deletion and enforces ownership or `:all` scope
Admin problem routes MUST support listing, inspecting, creating (`problem:create`), and updating (`problem:update` prefix with `PolicyGuard::require_owner_or_permission` against `problem:update:all`) problems, and MUST NOT expose any problem deletion endpoint. Duplicate `display_id` MUST return HTTP 409 `ErrorCode::ProblemAlreadyExists`, and every write MUST persist `operation_log` in the same transaction.

#### Scenario: Teacher attempts to update another author's problem
- **WHEN** a `teacher` holding `problem:update` (without `problem:update:all`) submits `PUT /api/admin/problems/{id}` for a problem created by another user
- **THEN** the API rejects the update with HTTP 403 `ErrorCode::PermResourceOwnershipRequired`

#### Scenario: Problem editor updates another author's problem
- **WHEN** a `problem_editor` holding `problem:update:all` submits a valid `PUT /api/admin/problems/{id}`
- **THEN** the API persists the changes and writes an `operation_log` record in the same transaction

### Requirement: Active contest lock blocks unhiding problems bound to ongoing visible contests
When `PUT /api/admin/problems/{id}` transitions `visibility` from any non-public value (`visibility != 1`) to `1` (public), the service MUST check whether the problem is linked to any visible contest (`contest.is_visible = TRUE`) with `contest.end_time > NOW()` and reject the transition with HTTP 403 `ErrorCode::ProblemLockedByActiveContest` while still allowing statement, limit, or testcase edits.

#### Scenario: Unhiding a problem linked to an active visible contest is rejected
- **WHEN** an admin attempts to change `visibility` from `2` (or any non-`1` value) to `1` on a problem bound to a visible contest whose `end_time` is in the future
- **THEN** the transaction aborts and returns HTTP 403 `ErrorCode::ProblemLockedByActiveContest`

### Requirement: Judge mode validation and atomic judge_version increment keep judging consistent
Problem writes MUST validate field formats/ranges (field-specific HTTP 400 `ValidationFailed`) separately from domain errors (`SubmissionLanguageUnsupported` 400, `ProblemAlreadyExists` 409). `GET /api/admin/problems/{id}` MUST return only enabled `language_ids`. `spj`/`interactive` require non-empty `spj_code` and enabled `is_spj` language (`default` clears both). Judge-affecting edits MUST increment `problem.judge_version`.

#### Scenario: Problem update returns specific validation reason for invalid field values while preserving domain error codes
- **WHEN** an authorized editor sends `PUT /api/admin/problems/{id}` with an out-of-range limit, invalid `display_id`, `visibility = 0`, NUL byte, non-BMP title exceeding 128 Unicode scalar values, or a single example input/output exceeding 65,536 UTF-8 bytes
- **THEN** the API rejects the request with HTTP 400 `ErrorCode::ValidationFailed` and a safe field-specific message without disclosing internal diagnostics
- **AND** submitting a disabled or non-existent `language_id` continues to return HTTP 400 `ErrorCode::SubmissionLanguageUnsupported`, and a duplicate `display_id` continues to return HTTP 409 `ErrorCode::ProblemAlreadyExists`

#### Scenario: Admin detail excludes disabled legacy language links so saving edits succeeds
- **WHEN** a migrated problem in `problem_language` references both an enabled language (`C++ 17`) and a disabled legacy language (`Python2`)
- **THEN** `GET /api/admin/problems/{id}` returns only enabled language IDs in `language_ids`
- **AND** saving the problem via `PUT /api/admin/problems/{id}` succeeds without failing on invisible disabled language IDs

#### Scenario: Judge-affecting update increments judge_version
- **WHEN** `PUT /api/admin/problems/{id}` modifies `time_limit_ms`, `memory_limit_mb`, `stack_limit_mb`, `remove_end_blank`, `judge_mode`, `judge_case_mode`, SPJ settings, or `language_ids`
- **THEN** `problem.judge_version` increments by 1 in the same database transaction

#### Scenario: Omitted judge_case_mode defaults to fail_fast
- **WHEN** `POST /api/admin/problems` omits `judge_case_mode`
- **THEN** the problem is stored with `judge_case_mode = "fail_fast"` and detail endpoints return `judge_case_mode: "fail_fast"`

#### Scenario: Non-SPJ language rejected for SPJ mode
- **WHEN** a request sets `judge_mode = "spj"` with a language whose `is_spj` is `FALSE` or empty `spj_code`
- **THEN** the API rejects the request with HTTP 400 `ErrorCode::ValidationFailed`

### Requirement: Problem statement image upload writes UUID files under problem upload storage
`POST /api/admin/uploads/problem` MUST run in `authenticated_uploads`, require `problem:create` or `problem:update` prefix permission, validate image format and size via `StoragePaths`, persist a UUID-named file under `upload/problem/`, record `operation_log` (removing orphan files on audit failure), and return `/api/uploads/problem/<filename>`.

#### Scenario: Authorized problem author uploads a statement image
- **WHEN** a user with `problem:create` uploads a valid PNG to `POST /api/admin/uploads/problem`
- **THEN** the image is stored under `upload/problem/<uuid>.png`, an `operation_log` row is recorded, and the URL `/api/uploads/problem/<uuid>.png` is returned

### Requirement: Admin checker compile dry-run routes proxy to rhenium-judger behind problem:update authorization
`rhenium-api` MUST expose `POST /api/admin/problems/compile-spj` and `POST /api/admin/problems/compile-interactive` in the `authenticated` tier guarded by `problem:update` and declared in OpenAPI. Each route MUST fail closed with `503` when `JUDGER_INTERNAL_TOKEN` is unset, validate bounded checker code and language, forward with `X-Internal-Token`, and redact upstream internals.

#### Scenario: Authorized problem editor dry-runs SPJ compilation through rhenium-api
- **WHEN** a caller holding `problem:update` submits valid C++ SPJ code (`<= 65_536` bytes, no NUL) and `language = "C++ 17"` to `POST /api/admin/problems/compile-spj` while `JUDGER_INTERNAL_TOKEN` is configured
- **THEN** `rhenium-api` forwards the request to `rhenium-judger`'s `/internal/compile-spj` with `X-Internal-Token` and returns HTTP 200 with `{ ok, compile_output }`

#### Scenario: Caller lacking problem:update or unconfigured internal token is rejected fail-closed
- **WHEN** a user without `problem:update` invokes `POST /api/admin/problems/compile-spj`
- **THEN** the API rejects the request with HTTP 403 before invoking `rhenium-judger`
- **AND** when an authorized caller invokes the route while `JUDGER_INTERNAL_TOKEN` is unset, the API returns HTTP 503 `ErrorCode::ServiceUnavailable` without making an outbound call

### Requirement: Classic problem catalog displays 6-color attempt status tags and 6 readable two-decimal verdict bars
The Classic problem catalog MUST render `user_status` as a 6-color Tag (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow; omitted when `null`) and render all 6 verdict progress bars (`AC/WA/TLE/MLE/RE/CE`, yellow-filled `CE`) with two-decimal percentages (`0.00%`) centered inside normal-width fills and on a status-colored centered badge for zero/narrow fills without distorting bar proportions.

#### Scenario: Classic problem list renders user status tag and readable verdict bars across zero, narrow, and full ratios
- **WHEN** the Classic problem list renders rows with mixed `user_status` values (`null`, `AC`, `WA`, `TLE`, `MLE`, `RE`, `CE`) and verdict ratios `0/0`, `0/10`, `1/80`, and `10/10` (including `ce_count > 0`)
- **THEN** unattempted rows render no status Tag, attempted rows render the matching color Tag, and all 6 bars display readable `0.00%`, `0.00%`, `1.25%`, and `100.00%` text without `NaN` with narrow/zero centered badges colored to match each verdict status while keeping filled widths strictly proportional

### Requirement: Classic problem catalog tag filter toggles off when the active tag is clicked again
Clicking a tag in the Classic problem catalog MUST filter by that `tag_id` (resetting to page 1) and visually highlight it as active; clicking the currently active tag again MUST clear `tag_id` and reload the unfiltered page 1 catalog.

#### Scenario: Clicking an active problem tag clears the tag filter
- **WHEN** a user clicks tag `DP` to filter the problem list and clicks `DP` a second time
- **THEN** the first click requests `GET /api/problems` with `tag_id = DP` and marks `DP` active, and the second click clears `tag_id` and reloads page 1 without a tag filter

### Requirement: Local dev scripts ensure one effective random JUDGER_INTERNAL_TOKEN and checker modal tracks active-draft compile state
Local dev scripts MUST ensure `.env` holds one effective per-environment random `JUDGER_INTERNAL_TOKEN` (appending only if absent, replacing empty assignments in place, removing leading empty lines that shadow a custom non-empty value, and warning without printing secrets when an external env var is empty) while keeping runtime HTTP 503 fail-closed. The Classic checker modal MUST show compile-success confirmation only for the active draft's `ok: true` result.

#### Scenario: Env helper repairs missing, empty, or shadowed JUDGER_INTERNAL_TOKEN idempotently
- **WHEN** the local `.env` helper runs on files with (a) missing key, (b) empty assignment, (c) custom non-empty value, or (d) a leading empty line followed by a custom non-empty value
- **THEN** real `dotenvy` loading yields a consistent non-empty token for both `rhenium-api` and `rhenium-judger` (preserving custom values and generating a random token otherwise), a repeat run leaves `.env` unchanged, and runtime services without a configured token still fail closed with HTTP 503

#### Scenario: Checker modal reports compile success only for the current draft snapshot
- **WHEN** an editor compiles SPJ or interactive code in `ProblemEdit.vue`
- **THEN** an `ok: true` response for the active draft shows compile-success feedback inside the modal, a failure response shows the diagnostic, editing code or language immediately clears prior success feedback, and a late `ok: true` response from a superseded draft does not falsely report success

### Requirement: Public and administrative problem catalogs apply different ID orders
The public catalog MUST order by `problem.id ASC` and the administrative catalog MUST order by `problem.id DESC`, both before applying pagination and in the returned page. Both MUST return the total for the same query filters.

#### Scenario: Public and administrative catalogs apply their respective order across page boundaries
- **WHEN** a caller reads both catalogs at page size 2 and the same filters select internal IDs 8, 11 and 24
- **THEN** the public pages contain [8, 11] and [24], the administrative pages contain [24, 11] and [8], and both return the correct filtered total of 3
- **AND** further pages return no items with total still 3, and an empty filter result returns no items and total 0

### Requirement: Classic admin problem list displays author metadata and linked titles
`GET /api/admin/problems` MUST include the problem's creation time, row update time, and nullable nicknames of its creator and last core-configuration editor on each item. Classic MUST show nonblank nicknames, use `—` for unavailable nicknames or timestamps and render titles as blue links to the authorized problem detail route.

#### Scenario: Present and missing account references are rendered without dropping problems
- **WHEN** authorized staff browse problems whose creator or editor account is missing or has a blank nickname
- **THEN** each matching problem still counts and appears, the affected name cell shows `—`, and any available timestamp is independently displayed
- **AND** a valid nonblank nickname is displayed for each available actor, and each blue title is navigable with pointer and keyboard through the existing detail access policy

#### Scenario: Testcase-only maintenance advances the problem row timestamp independently of the editor
- **WHEN** a testcase-only update advances the timestamp on a problem last edited by another core-configuration editor
- **THEN** the list displays the newer problem row update time and retains the last core-configuration editor's nickname
- **AND** the interface identifies the distinct meanings of the editor and time fields

#### Scenario: Public and unauthorized reads do not receive administrative metadata
- **WHEN** a caller views the public catalog or an unauthorized caller requests the admin catalog
- **THEN** the public payload excludes administrative audit fields and the admin read is rejected under the existing policy

### Requirement: Classic problem creation and editing retain draft values in collapsed advanced settings
Classic problem creation and editing MUST collapse advanced judging controls while preserving edited and hydrated values. Under `spj` or `interactive`, `spj_language` MUST default to canonical `"C++ 11"` (displayed as `"C++"`) ONLY when blank or invalid, preserving valid non-default selections across hydration and `spj` ↔ `interactive` switches. Hidden-field validation failures MUST open the section, focus the field, and report via TopCenter Toast.

#### Scenario: Default SPJ language fills blank states without overwriting valid saved selections
- **WHEN** an editor switches `default` → `spj`/`interactive` (or hydrates a blank-language checker problem in either async load order or after switching problem IDs in the same component)
- **THEN** `draft.spj_language` fills with canonical `"C++ 11"` (displayed as `"C++"`) and compile/save requests send `"C++ 11"`
- **AND** switching `spj` ↔ `interactive` on a draft whose language is `"C++ 20 With O2"` preserves `"C++ 20 With O2"`, and loading an existing saved `"C++ 17"` SPJ problem preserves `"C++ 17"` without falsely forcing recompilation

#### Scenario: Hidden advanced fields retain defaults, edits and saved settings
- **WHEN** the user creates a problem with advanced settings untouched, or loads an existing problem and changes an advanced option before closing the section
- **THEN** the create request includes existing draft defaults, and the edit request retains the loaded and changed values even when submitted with the section closed

#### Scenario: Advanced validation locates the failed field and preserves draft
- **WHEN** an authorized editor attempts to save with an invalid stack limit, out-of-range limit, invalid `display_id`, NUL byte, oversized title/example, or incomplete checker settings from the closed section
- **THEN** the section opens when the failed field is inside advanced settings, the first relevant field or checker action receives focus, the actionable error is shown via TopCenter PrimeVue Toast, and the draft remains available for correction
- **AND** checker compilation feedback still corresponds to the active draft and existing compile permissions and testcase management controls apply

### Requirement: Problem submission statistics endpoint uses 30-second distributed-lock caching with visibility enforcement
`GET /api/problems/{id}/statistics` MUST run in `authenticated`, enforce authoritative visibility and `problem:view:all` checks on BOTH normal `AuthzContext` (`Ok(Some(_))`) and explicit `Ok(None)` fallback paths (failing closed without caching 403/404) BEFORE touching shared cache, and load `{ problem_id, submission_count, ac_count, wa_count, tle_count, mle_count, re_count, ce_count }` through `CacheClient::get_or_load_locked` (`SharedCacheFamily::ProblemStatistics`, 30s TTL).

#### Scenario: Authorized caller fetches 30-second cached problem statistics while hidden problems stay protected
- **WHEN** a privileged viewer warms `GET /api/problems/{id}/statistics` for a hidden problem and a standard user subsequently requests it on either the normal `AuthzContext` path or the `Ok(None)` fallback path, and a public problem transitions to hidden while its 30-second statistics cache is hot
- **THEN** the public problem returns HTTP 200 with 6-verdict counts loaded under the 30-second distributed lock (zero counts when `problem_statistics` has no row yet)
- **AND** the hidden problem and newly hidden problem both return HTTP 403 `ErrorCode::ProblemHidden` without poisoning the shared cache, a missing problem returns HTTP 404 `ErrorCode::ProblemNotFound`, and an anonymous caller returns HTTP 401 `ErrorCode::AuthUnauthorized`

### Requirement: Classic navigation bar and problem detail present ordered metadata, author, and closable 30s statistics
`AppTopBar.vue` MUST place「排行榜」after「反馈」and before「管理」, suppress `<MegaMenu>` arrow-key nav switching, display user avatars with `pi-user` fallback, structure the account dropdown header, and link「安全设置」to `/users/{id}?tab=security`. `ProblemStatement.vue` MUST omit testcase mode and stack-limit tags, render `题目ID / 时间限制 / 空间限制 / 判题模式 / 类型: ACM` (`warn` yellow), show `出题人`, and render a closable 30s 6-verdict card.

#### Scenario: Classic problem detail orders metadata tags, shows author, and toggles 30s statistics polling
- **WHEN** a user opens a practice or contest problem detail page in Classic UI
- **THEN** the metadata row omits testcase mode and stack-limit tags and renders `题目ID`, `时间限制`, `空间限制`, `判题模式`, and `类型: ACM` (styled with PrimeVue `severity="warn"` yellow) in order, and the top-right card displays `出题人` (`creator_nickname || creator_username || '—'`)
- **AND** the right sidebar displays the 6-verdict statistics card (without problem title) below tags polling every 30s; clicking close hides the card and stops polling, reopening resumes polling, and route switch or unmount clears timers and discards stale responses

#### Scenario: Classic top navigation bar positions Ranklist after Feedback and before Admin
- **WHEN** `AppTopBar.vue` renders navigation items for an authenticated user
- **THEN** the item order is `首页`, `题目`, `评测`, `比赛`, `反馈`, `排行榜`, followed by `管理` (when authorized)
- **AND** clicking a navigation item and pressing `ArrowLeft` or `ArrowRight` does not move topbar menu focus or switch pages while page scrolling remains unaffected

#### Scenario: Classic topbar renders user avatar with fallback and links Security to profile tab
- **WHEN** an authenticated user with a valid avatar, a broken avatar URL, or no avatar opens the topbar account menu
- **THEN** the topbar trigger renders the avatar image when valid and falls back cleanly to `pi-user` when missing or broken, the dropdown displays a structured account header, and clicking「安全设置」navigates to `/users/{id}?tab=security`

### Requirement: Classic admin problem list provides clean toolbar spacing, explicit own-only toggle label, and consistent title link styling
`ProblemList.vue` MUST omit dead remote-OJ placeholder spacing and redundant audit hint copy above the table, render a visible clickable label「只显示自己创建的题目」beside the own-problems `ToggleSwitch`, and style problem title links consistently with Classic `StatusIndex.vue` (`text-blue-400 hover:text-blue-600`).

#### Scenario: Admin views the problem list toolbar and table
- **WHEN** an authorized admin opens `/admin/problems`
- **THEN** the header displays the clickable text label「只显示自己创建的题目」beside the switch, the toolbar omits the invisible `+ 添加远程OJ题目` spacer, the audit hint paragraph above the table is absent, and problem titles render in Classic link blue (`text-blue-400 hover:text-blue-600`)
