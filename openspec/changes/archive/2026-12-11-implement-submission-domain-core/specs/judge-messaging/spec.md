## ADDED Requirements

### Requirement: Internal judge task and result payloads are self-contained without exposing internal contracts in HTTP OpenAPI
`InternalJudgeTask` MUST carry source code, language metadata and compile command, `judge_mode`, SPJ/interactive source and language, `remove_end_blank`, effective resource limits, and enabled testcase file metadata (excluding testcase file bytes) so stateless `rhenium-judger` executes without PostgreSQL access. `InternalJudgeResult` MUST carry `cases: Vec<InternalJudgeCaseResult>` for `submission_case` persistence. Legacy `JudgeTaskMessage` MUST be removed from HTTP OpenAPI and `contracts/ts/`.

#### Scenario: Self-contained judge task and per-case result round-trip through JSON
- **WHEN** `InternalJudgeTask` and `InternalJudgeResult` (with per-case results) are serialized and deserialized as plain JSON
- **THEN** all execution metadata, dual versions (`problem_judge_version`, `submission_judge_version`), and per-case outcomes round-trip faithfully without testcase file bytes
- **AND** `contracts/openapi.json` and `contracts/ts/` contain no `JudgeTaskMessage` schema
