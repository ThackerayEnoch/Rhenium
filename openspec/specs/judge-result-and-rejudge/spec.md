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
`POST /api/admin/rejudge` MUST require `judge:rejudge` before DB extraction, enforce scope ownership and a `5000`-row cap across `submission`, `problem`, `contest`, and `contest_problem` scopes, reset matched rows to `Pending` with `judge_version + 1`, delete stale `submission_case` rows, idempotently recalculate statistics without `-1` decrements, bump affected `user_profile` and `contest_rank` epochs in-transaction, write `operation_log`, and re-dispatch tasks.

#### Scenario: Rejudge recalculates problem and user statistics idempotently without subtractive decrements
- **WHEN** an authorized administrator triggers `POST /api/admin/rejudge` for a valid scope
- **THEN** the transaction resets matched submissions to `Pending`, bumps `judge_version`, clears their `submission_case` rows, recomputes affected `problem_statistics`, `user_solved_problem`, and `user_statistics` via `COUNT(*) FILTER` over remaining terminal `submission` rows, atomically increments affected `user_profile` and `contest_rank` epochs (rolling back the entire transaction if `contest_rank` epoch bump fails), records `operation_log`, invalidates affected caches post-commit, and re-enqueues and publishes `InternalJudgeTask` messages

#### Scenario: Unauthorized caller or oversized rejudge batch is rejected
- **WHEN** a caller lacking `judge:rejudge` invokes `POST /api/admin/rejudge`
- **THEN** the middleware rejects the request with HTTP 403 `PermForbidden` before acquiring a database connection
- **AND** an authorized batch matching more than 5000 submissions is rejected with HTTP 400 `ValidationFailed`
