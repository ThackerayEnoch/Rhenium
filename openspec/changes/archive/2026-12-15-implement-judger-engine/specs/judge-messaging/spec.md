# judge-messaging Delta Specification

## MODIFIED Requirements

### Requirement: Internal judge task and result payloads are self-contained without exposing internal contracts in HTTP OpenAPI
`InternalJudgeTask` MUST carry source code, language metadata, `judge_mode`, `judge_case_mode` (defaulting to `fail_fast`), SPJ/interactive source and language, `remove_end_blank`, limits, and testcase metadata (without file bytes) so `rhenium-judger` runs without PostgreSQL. `InternalJudgeResult` MUST carry `cases`, and `Started` MAY advance directly to `Judging` for interpreted languages. Legacy `JudgeTaskMessage` MUST remain absent from OpenAPI and `contracts/ts/`.

#### Scenario: Self-contained judge task and per-case result round-trip through JSON
- **WHEN** `InternalJudgeTask` (including `judge_case_mode`) and `InternalJudgeResult` (with per-case results) are serialized and deserialized as plain JSON
- **THEN** all execution metadata, `judge_case_mode` (defaulting to `fail_fast` if absent), dual versions (`problem_judge_version`, `submission_judge_version`), and per-case outcomes round-trip faithfully without testcase file bytes
- **AND** `contracts/openapi.json` and `contracts/ts/` contain no `JudgeTaskMessage` schema
