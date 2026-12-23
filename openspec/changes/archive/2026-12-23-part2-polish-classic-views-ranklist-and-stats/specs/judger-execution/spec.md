## MODIFIED Requirements

### Requirement: Case scheduling honors problem judge_case_mode with throttled progress updates
`rhenium-judger` MUST short-circuit on the first non-`Accepted` case under `fail_fast`, and MUST execute all enabled cases under `all_cases` using shared `Arc<InternalJudgeTask>` data and a bounded sliding-window scheduler (`min(4, max_concurrency)` active tasks) with deterministic verdict precedence (`SE > RE > MLE > TLE > WA > PE > AC`), emitting `completed_cases`, `passed_cases`, and `total_cases` on `Started`, throttled `Progress(Judging)` (`>= 500ms`), and `Finished` results.

#### Scenario: fail_fast stops on the first failing testcase while all_cases evaluates every case
- **WHEN** a 3-case task fails on case 1 with `WrongAnswer`
- **THEN** under `fail_fast`, `rhenium-judger` stops after case 1 and returns 1 case result with verdict `WrongAnswer`, `completed_cases = Some(1)`, `passed_cases = Some(0)`, `total_cases = Some(3)`
- **AND** under `all_cases`, `rhenium-judger` executes all 3 cases with at most `min(4, max_concurrency)` active tasks, emits throttled `Progress(Judging)` updates whose `completed_cases` reflects all finished cases (including non-AC cases), sorts results by `seq`, and finishes with `completed_cases = Some(3)` and deterministic severity precedence
