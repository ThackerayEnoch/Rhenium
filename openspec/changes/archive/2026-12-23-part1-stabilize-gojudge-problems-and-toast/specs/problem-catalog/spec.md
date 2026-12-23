## MODIFIED Requirements

### Requirement: Public problem catalog and detail enforce visibility with explicit 403 on hidden problems
`GET /api/problems` and `/problems/{id}` MUST run in `authenticated`. The public and administrative lists MUST include `is_solved`, `user_status`, `wa_count`, `tle_count`, `mle_count`, `re_count`, and `ce_count` (`ce_count` also in `/problems/{id}`). Without `problem:view:all`, callers see only `visibility = 1`, and ANY problem whose `visibility != 1` MUST return HTTP 403 `ErrorCode::ProblemHidden`. `/problems/{id}` loads static body via `get_or_load_locked` and merges caller `is_solved`/stats.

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
- **THEN** the API returns HTTP 200 combining the locked shared static detail with caller `is_solved` and verdict counts (`wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`), excluding `compile_command`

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
