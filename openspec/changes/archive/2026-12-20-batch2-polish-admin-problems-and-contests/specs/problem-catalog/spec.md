# Spec Delta

## MODIFIED Requirements

### Requirement: Public problem catalog and detail enforce visibility with explicit 403 on hidden problems
`GET /api/problems` and `/problems/{id}` MUST run in `authenticated`. The public and administrative lists MUST include `is_solved`, `user_status`, `wa_count`, `tle_count`, `mle_count`, `re_count`, and `ce_count` (`ce_count` also in `/problems/{id}`). Without `problem:view:all`, callers see only `visibility = 1` (`403 ProblemHidden`). `/problems/{id}` loads static body via `get_or_load_locked` and merges caller `is_solved`/stats.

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
Classic problem creation and editing MUST initially collapse code sharing, stack limit, judging mode and checker controls, evaluation-data mode, trailing-space handling and testcase-result visibility under advanced settings. Collapsing MUST preserve edited and hydrated values. A validation failure for a hidden field MUST reveal the relevant control and an actionable error.

#### Scenario: Hidden advanced fields retain defaults, edits and saved settings
- **WHEN** the user creates a problem with advanced settings untouched, or loads an existing problem and changes an advanced option before closing the section
- **THEN** the create request includes existing draft defaults, and the edit request retains the loaded and changed values even when submitted with the section closed

#### Scenario: Advanced validation locates the failed field and preserves draft
- **WHEN** an authorized editor attempts to save with an invalid stack limit or incomplete checker settings from the closed section
- **THEN** the section opens, the first relevant field or checker action receives focus and visible feedback, and the draft remains available for correction
- **AND** checker compilation feedback still corresponds to the active draft and existing compile permissions and testcase management controls apply
