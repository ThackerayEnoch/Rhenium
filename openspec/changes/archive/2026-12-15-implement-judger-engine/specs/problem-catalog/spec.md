# problem-catalog Delta Specification

## MODIFIED Requirements

### Requirement: Judge mode validation and atomic judge_version increment keep judging consistent
Problem creation and updates MUST validate limits, examples, tags, `judge_case_mode` (`fail_fast` default or `all_cases`), and enabled languages (`400 SubmissionLanguageUnsupported` if invalid). `spj`/`interactive` require non-empty `spj_code` and an enabled `is_spj = TRUE` language; `default` clears both. Detail DTOs MUST expose `judge_case_mode`, and judge-affecting edits MUST increment `problem.judge_version`.

#### Scenario: Judge-affecting update increments judge_version
- **WHEN** `PUT /api/admin/problems/{id}` modifies `time_limit_ms`, `memory_limit_mb`, `stack_limit_mb`, `remove_end_blank`, `judge_mode`, `judge_case_mode`, SPJ settings, or `language_ids`
- **THEN** `problem.judge_version` increments by 1 in the same database transaction

#### Scenario: Omitted judge_case_mode defaults to fail_fast
- **WHEN** `POST /api/admin/problems` omits `judge_case_mode`
- **THEN** the problem is stored with `judge_case_mode = "fail_fast"` and detail endpoints return `judge_case_mode: "fail_fast"`

#### Scenario: Non-SPJ language rejected for SPJ mode
- **WHEN** a request sets `judge_mode = "spj"` with a language whose `is_spj` is `FALSE` or empty `spj_code`
- **THEN** the API rejects the request with HTTP 400 `ErrorCode::ValidationFailed`
