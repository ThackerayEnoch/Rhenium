## MODIFIED Requirements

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
