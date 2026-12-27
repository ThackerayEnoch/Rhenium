# judge-result-and-rejudge Specification

## Purpose

Defines how `rhenium-api` consumes `judge.result` callbacks with compare-and-set version guards and atomic statistics updates, and how administrators trigger audited multi-scope rejudges with idempotent statistics recalculation.

## Requirements

### Requirement: The judge.result consumer applies compare-and-set state transitions and atomic statistics updates
The `rhenium-api` background consumer MUST process `judge.result` with manual acknowledgements, rejecting malformed payloads or unknown `submit_id`s without requeue (`judge.result.dlq`), ignoring stale `submission_judge_version` or already-terminal rows idempotently, advancing intermediate states monotonically, and claiming terminal verdicts via single-transaction CAS (`WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7)`) with `submission_case` upsert and atomic statistics updates.

#### Scenario: Terminal judge result updates submission, cases, statistics, and caches atomically
- **WHEN** a valid `Finished` `InternalJudgeResult` matches the submission's `judge_version` while `status` is intermediate
- **THEN** a single PostgreSQL transaction claims the terminal status, upserts `submission_case`, atomically increments `problem_statistics`, `user_solved_problem` (counting contest AC and incrementing `solved_count` only on first AC), `user_statistics`, and the caller's `user_profile` cache epoch without incrementing `contest_rank` epoch
- **AND** after commit the consumer removes `JudgePendingQueue`, updates terminal `JudgeStatusCache`, invalidates `UserStats` and `UserProfile` (leaving `ContestRank` to expire via its 5-second coalescing window), logs `SystemError` to `SystemErrorLogger(Judger)`, and acknowledges the message

#### Scenario: Stale or duplicate result delivery is ignored without double-counting statistics
- **WHEN** a `judge.result` message arrives with an older `submission_judge_version` or for a submission already in a terminal status
- **THEN** the consumer leaves `submission`, `problem_statistics`, `user_statistics`, and `cache_epoch` untouched and acknowledges the delivery

#### Scenario: Malformed payload is rejected to the dead-letter queue
- **WHEN** a delivery on `judge.result` cannot be deserialized as `InternalJudgeResult` or references a non-existent `submit_id`
- **THEN** the consumer records an API `SystemErrorRecord` and rejects the delivery with `requeue = false`

### Requirement: Administrative rejudge resets submissions, increments judge_version, and idempotently recalculates statistics
`POST /api/admin/rejudge` MUST require `judge:rejudge`, enforce ownership and a `5000`-row cap across supported scopes, reset rows to `Pending` (`judge_version + 1`), delete `submission_case`, recalculate statistics idempotently, bump `user_profile`/`contest_rank` epochs, log `operation_log`, and execute commit, invalidation, and bounded multi-channel Redis + RabbitMQ batch dispatch inside one managed task without new tables.

#### Scenario: Rejudge recalculates problem and user statistics idempotently without subtractive decrements
- **WHEN** an authorized administrator triggers `POST /api/admin/rejudge` for a valid scope
- **THEN** the transaction resets matched submissions to `Pending`, bumps `judge_version`, clears their `submission_case` rows, recomputes affected `problem_statistics`, `user_solved_problem`, and `user_statistics` via `COUNT(*) FILTER` over remaining terminal `submission` rows, atomically increments affected `user_profile` and `contest_rank` epochs (rolling back the entire transaction if `contest_rank` epoch bump fails), deduplicates task metadata lookups by `(problem_id, contest_id, language_id)`, records `operation_log`, invalidates affected caches post-commit, and dispatches `InternalJudgeTask` chunks concurrently across a single scoped `MqBatchPublisher` (up to 4 channels, 64 items per chunk constructed on demand)

#### Scenario: Managed rejudge task closes commit, invalidation, and dispatch cancellation windows with exact failure accounting
- **WHEN** the HTTP request future for `POST /api/admin/rejudge` is dropped while awaiting `COMMIT` receipt, cache invalidation, or mid-batch dispatch (or when a commit error rolls back the transaction)
- **THEN** commit failure rolls back with zero cache invalidations and zero MQ publishes, whereas HTTP disconnect/timeout after validation allows the spawned managed task to finish commit, invalidation, and all remaining dispatch chunks without stranding undispatched submissions in `Pending`
- **AND** stale Redis versions (`Ok(false)`) are skipped without incrementing `failed_count`, while Redis/MQ failures increment `failed_count`, record `SystemErrorRecord` with `delivery_uncertain`, and CAS-mark `SubmittedFailed (10)` only when the row is still at `(id, judge_version, status = 5)` without overwriting advanced states or newer versions

#### Scenario: Unauthorized caller or oversized rejudge batch is rejected
- **WHEN** a caller lacking `judge:rejudge` invokes `POST /api/admin/rejudge`
- **THEN** the middleware rejects the request with HTTP 403 `PermForbidden` before acquiring a database connection
- **AND** an authorized batch matching more than 5000 submissions is rejected with HTTP 400 `ValidationFailed`

#### Scenario: An authorized rejudge selects a historical contest submission for a removed problem
- **WHEN** a historical contest submission matches an authorized rejudge scope and its existing problem is no longer linked to that contest
- **THEN** its judge task retains the contest ID and uses the problem's default time, memory, and stack limits
- **AND** submissions with a current lineup binding continue using the configured contest overrides where present

#### Scenario: Rejudge validates judge data before resetting submissions
- **WHEN** a matched submission references a missing problem or language, or a matched problem has no enabled testcases
- **THEN** the API returns the applicable problem-not-found error, `SubmissionLanguageUnsupported` with the missing language ID, or `ProblemTestcaseMissing` listing the affected problem IDs
- **AND** the failed request changes no judge versions or submission state and publishes no tasks

### Requirement: Authorized empty rejudge batches succeed and are audited

`POST /api/admin/rejudge` MUST return HTTP 200 with `total_count: 0` and `failed_count: 0` when an authorized problem, contest, contest-problem, or stuck scope matches no submissions. The API MUST check scope permissions and required resource existence and audit `total_count: 0`. A missing single submission MUST return HTTP 404 `SUBMISSION_NOT_FOUND`. The 5,000-row cap still applies.

#### Scenario: A problem has contest submissions and practice submissions are requested

- **WHEN** an authorized operator requests a problem rejudge with `include_contest: false` for an existing problem that has only contest submissions
- **THEN** the response is HTTP 200 with zero counts, the operation log records zero matched submissions, and the API changes no submissions and dispatches no tasks

#### Scenario: An empty selection cannot bypass access or existence checks

- **WHEN** the requested problem or contest does not exist, the actor cannot rejudge the requested scope, or the requested single submission does not exist
- **THEN** the API returns the applicable resource HTTP 404 or authorization HTTP 403
