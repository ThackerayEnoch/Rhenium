## MODIFIED Requirements

### Requirement: Stateless judger executes tasks via go-judge without DB, Redis, or testcase mounts
`rhenium-judger` MUST consume `judge.task` with manual acks and `Semaphore(max_concurrency)` backpressure, execute code via `go-judge` (sending `Authorization: Bearer <token>` on `/run` and `/file` calls when `GO_JUDGE_TOKEN` is configured), and publish confirm-acked `judge.result` events. It MUST NOT depend on PostgreSQL, Redis, or business crates, and `go-judge` MUST mount no testcase volumes.

#### Scenario: Small and large testcase inputs transfer safely without host mounts or Redis caching
- **WHEN** `rhenium-judger` loads testcase files for a problem from `DATA_DIR/judge/testcase/problem_{id}`
- **THEN** it resolves every filename through `StoragePaths::resolve_existing_file_within` (rejecting path traversal and symlinks)
- **AND** inputs `<= 1 MiB` are transmitted inline via `MemoryFile` while inputs `> 1 MiB` are uploaded via `POST /file` into a reference-counted bounded LRU `fileId` cache whose evictions and invalidations defer `DELETE /file/{id}` until no in-flight task holds a reference, and whose shutdown cleanup deletes remaining cached files

#### Scenario: Eviction or invalidation does not delete an in-use remote testcase file
- **WHEN** task A holds a cached `Arc<RemoteFileGuard>` for a remote file while concurrent cache insertions evict or invalidate that entry
- **THEN** `RemoteFileCache` removes its own cache entry without sending `DELETE /file/{id}` while task A's reference is still alive
- **AND** `DELETE /file/{id}` is issued only after the last reference to that file is dropped

#### Scenario: Missing remote dependencies self-heal once across stdin, answer, and checker artifacts
- **WHEN** `go-judge` rejects `/run` with HTTP `404` missing `fileId` or returns `File Error` (`fileError`) for a cached `stdin`, `in`, `ans`, `checker`, or `interactor` artifact
- **THEN** `rhenium-judger` invalidates the stale cache entry (`RemoteFileCache` or `CheckerCache`, whose TTL is shorter than `ES_FILE_TIMEOUT`), re-uploads or recompiles the missing dependency while keeping the new guard alive, and retries `/run` at most once

#### Scenario: Configured go-judge token is transmitted as an Authorization Bearer header
- **WHEN** `GO_JUDGE_TOKEN` is configured to a non-empty secret and `rhenium-judger` invokes `go-judge` `/run`, `POST /file`, `GET /file/{id}`, or `DELETE /file/{id}`
- **THEN** `HttpGoJudgeClient` sends `Authorization: Bearer <token>` on each authenticated request
- **AND** requests without the matching Bearer token are rejected by `go-judge` (`ES_AUTH_TOKEN`) with HTTP 401

#### Scenario: Poison-pill task is rejected to the dead-letter queue without blocking workers
- **WHEN** `rhenium-judger` receives a delivery on `judge.task` that fails JSON deserialization or violates basic task invariants
- **THEN** it rejects the delivery with `requeue = false` so RabbitMQ routes it to `judge.task.dlq`

### Requirement: Sandbox status mapping, Default, SPJ, and Interactive modes emit contract-compliant verdicts
`rhenium-judger` MUST map `go-judge` `RunResult.status` before inspecting `exitStatus`, map `Output Limit Exceeded` to `RuntimeError (3)` with `"Output limit exceeded"`, strip `\0`, and cap `compile_output <= 16 KiB`, `error_message <= 4 KiB`, and `checker_message <= 1 KiB`. Every `Finished` callback MUST carry a non-intermediate status other than `SubmittedFailed`.

#### Scenario: Default mode distinguishes Accepted, PresentationError, and WrongAnswer in a single pass
- **WHEN** a user program finishes cleanly in `default` mode and its stdout differs from the reference answer only by trailing line whitespace or trailing blank lines (when `remove_end_blank = true`)
- **THEN** `rhenium-judger` retrieves raw stdout bytes up to `64 MiB` via `copyOutCached` + `GET /file/{id}` (decoupled from the `4 MiB` `/run` JSON metadata ceiling), always cleans up the cached stdout `fileId` via `RemoteFileGuard` on every exit path including `Output Limit Exceeded`, and returns `Accepted`
- **AND** when whitespace-collapsed tokens match but line/whitespace layout differs it returns `PresentationError`, otherwise `WrongAnswer`

#### Scenario: Missing stdout fileId on an Accepted run fails closed as SystemError
- **WHEN** `go-judge` returns `Accepted` in `default` or `spj` mode without a `stdout` `fileId`
- **THEN** `rhenium-judger` returns `SystemError` rather than fabricating an empty output
- **AND** a valid `fileId` whose `GET /file/{id}` payload is 0 bytes continues to be judged normally as legitimate empty output

#### Scenario: SPJ uses copyOutCached zero-disk transfer and pure testlib.h exit codes
- **WHEN** a user program finishes cleanly in `spj` mode
- **THEN** `rhenium-judger` requires the cached user stdout `fileId` (returning `SystemError` instead of fabricating empty output if omitted, while valid 0-byte `fileId`s proceed normally), passes it directly into the singleflight-compiled checker inside `go-judge` alongside `in` and `ans`, cleans up the remote `fileId` via `RemoteFileGuard`, and maps checker exit codes strictly as `0 -> Accepted`, `1 -> WrongAnswer`, `2 -> PresentationError`, and `>= 3` or abnormal termination `-> SystemError`

#### Scenario: Interactive mode prioritizes explicit interactor verdict over user SIGPIPE
- **WHEN** an `interactive` testcase runs user and interactor concurrently over dual proxy pipes (`pipeMapping`) and the interactor exits with code `1` (`WrongAnswer`) or `2` (`PresentationError`) before the user process terminates with `SIGPIPE`
- **THEN** the case verdict is `WrongAnswer` or `PresentationError` with the interactor's sanitized `stderr` as `checker_message`

### Requirement: Case scheduling honors problem judge_case_mode with throttled progress updates
`rhenium-judger` MUST short-circuit on the first non-`Accepted` case under `fail_fast`, and MUST execute all enabled cases under `all_cases` using shared `Arc<InternalJudgeTask>` data and a bounded sliding-window scheduler (`min(4, max_concurrency)` active tasks) with deterministic verdict precedence (`SE > RE > MLE > TLE > WA > PE > AC`), emitting throttled `Progress(Judging)` updates (`>= 500ms`) sorted by `seq`.

#### Scenario: fail_fast stops on the first failing testcase while all_cases evaluates every case
- **WHEN** a 3-case task fails on case 1 with `WrongAnswer`
- **THEN** under `fail_fast`, `rhenium-judger` stops after case 1 and returns 1 case result with verdict `WrongAnswer`
- **AND** under `all_cases`, `rhenium-judger` executes all 3 cases with at most `min(4, max_concurrency)` active tasks and shared `Arc<InternalJudgeTask>` data, sorts them by `seq`, and aggregates the final verdict by deterministic severity precedence

## ADDED Requirements

### Requirement: Judger dynamically budgets HTTP timeouts and classifies transient errors by type
`HttpGoJudgeClient` MUST size each `/run` HTTP request timeout to at least `max(configured_http_timeout, max_cmd_clock_limit + 30s)`, and `rhenium-judger` MUST classify sandbox failures using a typed error enum so consumer retries depend on structured transient classification rather than error message substrings.

#### Scenario: Long language-compensated or checker runs receive sufficient HTTP timeout headroom
- **WHEN** `rhenium-judger` submits a `/run` request whose maximum command `clockLimit` plus a `30s` scheduling margin exceeds `go_judge.http_timeout_secs`
- **THEN** `HttpGoJudgeClient` applies the larger computed timeout to that `/run` request without prematurely aborting a valid sandbox execution

#### Scenario: Consumer retries strictly on typed transient errors including body-read interruptions
- **WHEN** a sandbox call fails due to a transient transport error, response body read interruption, or HTTP `429`/`5xx`
- **THEN** `JudgeExecutor` marks the execution outcome as retryable so the consumer retries up to 2 times without matching error substrings
- **AND** non-transient failures such as response size limit overflow or invalid sandbox responses are not retried
