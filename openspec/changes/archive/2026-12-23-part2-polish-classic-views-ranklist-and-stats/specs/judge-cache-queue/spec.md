## MODIFIED Requirements

### Requirement: Judge status cache contains only lightweight status data
`JudgeStatusCache` MUST store only bounded progress metadata (`completed_cases`, `passed_cases`, `total_cases`, `time_ms`, `memory_kb`, `judger_node`, `updated_at`), validate `0 <= passed_cases <= completed_cases <= total_cases`, deserialize legacy entries, and advance same-version `Judging` CAS monotonically against `completed_cases ?? passed_cases` without regressing `passed_cases` or erasing `completed_cases` (upgrade/drain API consumers before new judgers).

#### Scenario: Cache an intermediate judge status
- **WHEN** the API stores `Pending` (`completed_cases = 0, passed_cases = 0, total_cases = 5`), `Compiling`, or `Judging` status updates, including mixed legacy (`completed_cases` omitted or JSON `null`) and new same-version `Judging` messages
- **THEN** the cached value contains submission identity, judge version, status, bounded progress metadata (`completed_cases`, `passed_cases`, `total_cases`), and update time without source code or diagnostics
- **AND** `LUA_STATUS_CAS` accepts non-AC progression (`(0,0) -> (1,0) -> (2,0)`), equal-value legacy-to-new upgrade (`(null,3) -> (3,3)`), and legacy forward progress merged with `completed_cases = passed_cases` (`(2,1) + (null,3) -> (3,3)`), while rejecting duplicates, `passed_cases` regression, and late lower-bound regressions such as `(null,3) -> (0,0)`

#### Scenario: Cache a terminal judge status
- **WHEN** the API stores a terminal judge status
- **THEN** the cached status receives a terminal-state retention policy distinct from the short-lived intermediate-state policy
- **AND** a terminal state overrides same-version `Judging`, a later judge version resets cleanly and cannot be overwritten by an older version, and legacy cached JSON lacking `completed_cases` still deserializes without error
