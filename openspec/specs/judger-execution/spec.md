# judger-execution Specification

## Purpose

Defines the stateless `rhenium-judger` execution engine contract: RabbitMQ `judge.task` consumption and confirm-acked `judge.result` reporting, zero-volume-mount `go-judge` sandbox orchestration, structured 7-language ACM profiles (`config/languages.toml`), `default` / `spj` / `interactive` verdict semantics, `fail_fast` vs `all_cases` case scheduling, enriched `/metrics/system` observability, and fail-closed `/internal/compile-*` endpoints.

## Requirements

### Requirement: Stateless judger executes tasks via go-judge without DB, Redis, or testcase mounts
`rhenium-judger` MUST consume `judge.task` with manual acks and `Semaphore(max_concurrency)` backpressure, run code via `go-judge` (Bearer auth when configured), and publish confirm-acked `judge.result` events without DB/Redis/testcase mounts. `delete_file` MUST use an isolated cleanup semaphore with `<= 5s` end-to-end timeout; `RemoteFileCache` MUST coalesce concurrent uploads cancel-safely; `CheckerCache` TTL MUST stay shorter than `GO_JUDGE_FILE_TIMEOUT`.

#### Scenario: Small and large testcase inputs transfer safely without host mounts or Redis caching
- **WHEN** `rhenium-judger` loads testcase files for a problem from `DATA_DIR/judge/testcase/problem_{id}`
- **THEN** it resolves every filename through `StoragePaths::resolve_existing_file_within` (rejecting path traversal and symlinks)
- **AND** inputs `<= 1 MiB` are transmitted inline via `MemoryFile` while inputs `> 1 MiB` are uploaded via `POST /file` into a reference-counted bounded LRU `fileId` cache whose evictions and invalidations defer `DELETE /file/{id}` until no in-flight task holds a reference, and whose shutdown cleanup deletes remaining cached files

#### Scenario: Concurrent cold-cache misses for the same large testcase coalesce into a single upload
- **WHEN** multiple concurrent judge tasks request the same `> 1 MiB` testcase digest on an empty `RemoteFileCache`
- **THEN** `RemoteFileCache::get_or_upload` issues only one `POST /file` upload and shares the resulting reference-counted `Arc<RemoteFileGuard>` across all callers
- **AND** if the leading upload fails or is cancelled mid-flight, waiting callers unblock cleanly and retry or observe the failure without deadlocking

#### Scenario: Sandbox file cleanup is isolated from execution permits and bounded end-to-end
- **WHEN** all `max_concurrency` execution permits on `HttpGoJudgeClient` are occupied by in-flight `/run` requests and a task invokes `delete_file`
- **THEN** `delete_file` executes via its dedicated cleanup semaphore without waiting for `/run` permits to free
- **AND** if all cleanup permits are also exhausted or the HTTP delete stalls, `delete_file` fails with a transient timeout error within `<= 5s` covering both permit wait and HTTP I/O

#### Scenario: Eviction or invalidation does not delete an in-use remote testcase file
- **WHEN** task A holds a cached `Arc<RemoteFileGuard>` for a remote file while concurrent cache insertions evict or invalidate that entry
- **THEN** `RemoteFileCache` removes its own cache entry without sending `DELETE /file/{id}` while task A's reference is still alive
- **AND** `DELETE /file/{id}` is issued only after the last reference to that file is dropped

#### Scenario: Missing remote dependencies self-heal once across stdin, answer, and checker artifacts
- **WHEN** `go-judge` rejects `/run` with HTTP `404` missing `fileId` or returns `File Error` (`fileError`) for a cached `stdin`, `in`, `ans`, `checker`, or `interactor` artifact
- **THEN** `rhenium-judger` invalidates the stale cache entry (`RemoteFileCache` or `CheckerCache`, whose TTL is derived as `min(timeout * 4 / 5, timeout - 60s)` with minimum valid `GO_JUDGE_FILE_TIMEOUT = 61s`, rejecting `<= 60s` at startup), re-uploads or recompiles the missing dependency while keeping the new guard alive, and retries `/run` at most once
- **AND** when an unrecoverable `File Error` has no recoverable dependency (`selected.is_empty()`), any `copy_out_cached` `fileId` produced by that `/run` batch is cleaned up and stripped before returning so no remote file leaks

#### Scenario: Configured go-judge token is transmitted as an Authorization Bearer header
- **WHEN** `GO_JUDGE_TOKEN` is configured to a non-empty secret and `rhenium-judger` invokes `go-judge` `/run`, `POST /file`, `GET /file/{id}`, or `DELETE /file/{id}`
- **THEN** `HttpGoJudgeClient` sends `Authorization: Bearer <token>` on each authenticated request
- **AND** requests without the matching Bearer token are rejected by `go-judge` (`ES_AUTH_TOKEN`) with HTTP 401

#### Scenario: Poison-pill task is rejected to the dead-letter queue without blocking workers
- **WHEN** `rhenium-judger` receives a delivery on `judge.task` that fails JSON deserialization or violates basic task invariants
- **THEN** it rejects the delivery with `requeue = false` so RabbitMQ routes it to `judge.task.dlq`

### Requirement: Structured language profiles compute ACM limits without shell interpolation
`rhenium-judger` MUST load language profiles from `config/languages.toml` (overridable via `RHENIUM_LANGUAGES_CONFIG`, embedded fallback) for all 12 seeded languages (`C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`, `Python 3`, `Java 17`, `Rust`, `Go`) using argv arrays, exact canonical name lookup (no runtime alias fallback), and explicit ACM compensation. Only `Java 17` compilation MAY invoke a fixed `/bin/sh -c` jar command.

#### Scenario: ACM language compensation scales Java and Python limits deterministically
- **WHEN** `rhenium-judger` computes effective execution limits for a problem with `time_limit_ms = 1000` and `memory_limit_mb = 256`
- **THEN** all C++ and C variants (`C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`) and `Rust` receive `1000 ms` and `256 MiB`, `Go` receives `1000 ms` and `320 MiB`, `Java 17` receives `2000 ms` and `576 MiB`, and `Python 3` receives `3000 ms` and `320 MiB`
- **AND** `With O2` C/C++ profiles include `-O2` in their compile argv while non-`With O2` C/C++ profiles omit `-O2`

#### Scenario: Interpreted language skips Compiling intermediate state
- **WHEN** `rhenium-judger` executes a `Python 3` submission whose language profile has no compilation step
- **THEN** it publishes `Started` directly with `status = Judging (7)` rather than `Compiling (6)`

#### Scenario: Unregistered language fails closed with an explicit error detail
- **WHEN** `rhenium-judger` receives a task whose `language_name` is not present in the loaded 12-language registry
- **THEN** it finishes the task with `JudgeStatus::SystemError` and a non-empty `error_message` identifying the unsupported language name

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
`rhenium-judger` MUST short-circuit on the first non-`Accepted` case under `fail_fast`, and MUST execute all enabled cases under `all_cases` using shared `Arc<InternalJudgeTask>` data and a bounded sliding-window scheduler (`min(4, max_concurrency)` active tasks) with deterministic verdict precedence (`SE > RE > MLE > TLE > WA > PE > AC`), emitting `completed_cases`, `passed_cases`, and `total_cases` on `Started`, throttled `Progress(Judging)` (`>= 500ms`), and `Finished` results.

#### Scenario: fail_fast stops on the first failing testcase while all_cases evaluates every case
- **WHEN** a 3-case task fails on case 1 with `WrongAnswer`
- **THEN** under `fail_fast`, `rhenium-judger` stops after case 1 and returns 1 case result with verdict `WrongAnswer`, `completed_cases = Some(1)`, `passed_cases = Some(0)`, `total_cases = Some(3)`
- **AND** under `all_cases`, `rhenium-judger` executes all 3 cases with at most `min(4, max_concurrency)` active tasks, emits throttled `Progress(Judging)` updates whose `completed_cases` reflects all finished cases (including non-AC cases), sorts results by `seq`, and finishes with `completed_cases = Some(3)` and deterministic severity precedence

### Requirement: Judger exposes enriched metrics and fail-closed token-authenticated compile dry-run endpoints
`GET /metrics/system` MUST return `ApiResponse` with `available_sandbox_permits`, `max_concurrency`, `active_tasks`, `uptime_secs`, zero-`unsafe` `memory_used_mb`, cached `go_judge_reachable`, and `node_id` without leaking tokens. `POST /internal/compile-spj` and `/internal/compile-interactive` MUST check `X-Internal-Token` in constant time against env-only `JUDGER_INTERNAL_TOKEN`, returning `503` when unset and `401` on mismatch.

#### Scenario: Internal compile endpoints fail closed when JUDGER_INTERNAL_TOKEN is unset or invalid
- **WHEN** a caller invokes `POST /internal/compile-spj` while `JUDGER_INTERNAL_TOKEN` is unset
- **THEN** `rhenium-judger` responds with HTTP `503` without calling `go-judge`
- **AND** when `JUDGER_INTERNAL_TOKEN` is set and the request omits or supplies a wrong `X-Internal-Token`, `rhenium-judger` responds with HTTP `401`

### Requirement: Judger dynamically budgets HTTP timeouts and classifies transient errors by type
`HttpGoJudgeClient` MUST size each `/run` HTTP request timeout to at least `max(configured_http_timeout, max_cmd_clock_limit + 30s)`, and `rhenium-judger` MUST classify sandbox failures using a typed error enum so consumer retries depend on structured transient classification rather than error message substrings.

#### Scenario: Long language-compensated or checker runs receive sufficient HTTP timeout headroom
- **WHEN** `rhenium-judger` submits a `/run` request whose maximum command `clockLimit` plus a `30s` scheduling margin exceeds `go_judge.http_timeout_secs`
- **THEN** `HttpGoJudgeClient` applies the larger computed timeout to that `/run` request without prematurely aborting a valid sandbox execution

#### Scenario: Consumer retries strictly on typed transient errors including body-read interruptions
- **WHEN** a sandbox call fails due to a transient transport error, response body read interruption, or HTTP `429`/`5xx`
- **THEN** `JudgeExecutor` marks the execution outcome as retryable so the consumer retries up to 2 times without matching error substrings
- **AND** non-transient failures such as response size limit overflow or invalid sandbox responses are not retried

### Requirement: Compose deployment configures disk-backed go-judge filestore and environment-isolated memory/parallelism defaults
`deploy/docker/Dockerfile.go-judge` and `deploy/compose.{dev,infra,prod}.yml` MUST configure `go-judge` with container-local disk filestore (`ES_DIR=/var/lib/go-judge`, mode `0700`, zero host testcase mounts), synchronized `GO_JUDGE_FILE_TIMEOUT` (`10m` default, passed to both `go-judge` and `rhenium-judger`), explicit `ES_PARALLELISM`, `GOMEMLIMIT`, `mem_limit`, and `pids_limit`, with prod defaults isolated from dev `.env` templates.

#### Scenario: Deployment manifests and effective configs align across dev, infra, and prod without cross-downgrade
- **WHEN** an operator renders `deploy/compose.dev.yml`, `deploy/compose.infra.yml`, and `deploy/compose.prod.yml` and inspects `deploy/docker/Dockerfile.go-judge`, `.env.example`, `docs/standards/security-and-testing.md`, and ADR-0002
- **THEN** `Dockerfile.go-judge` prepares `/var/lib/go-judge` (`0700`), all manifests set `ES_DIR`, `ES_FILE_TIMEOUT` (`10m` default), `ES_PARALLELISM`, `GOMEMLIMIT`, `mem_limit`, and `pids_limit` with zero testcase mounts on `go-judge`
- **AND** `rhenium-judger` receives the matching `GO_JUDGE_FILE_TIMEOUT` (`60s` rejected at startup; `61s -> 1s`, `5m -> 240s`, `10m -> 480s`), and `compose.prod.yml` uses prod-only variables so dev `2g`/`4` overrides still render prod `4g`/`8`/`8` while explicit `GO_JUDGE_PROD_*` / `JUDGER_PROD_MAX_CONCURRENCY` overrides take effect

#### Scenario: Isolated container verification proves disk-backed filestore and 3,000-submission rejudge stability
- **WHEN** the isolated container verification runs against a container built from `Dockerfile.go-judge` with `ES_DIR=/var/lib/go-judge` and executes a real batch rejudge of 3,000 known-passing C++ submissions across 3 testcases (including a shared `> 1 MiB` input)
- **THEN** `/var/lib/go-judge` resides on container disk (`0700`, not `/dev/shm` tmpfs) and reflects `POST /file` creation and `DELETE /file/{id}` removal
- **AND** all 3,000/3,000 submission IDs reach `Accepted` at the new `judge_version` with 3/3 executed `submission_case` rows each (failing the gate on any `CompileError`, `SystemError`, non-`Accepted`, stale `judge_version`, or unexecuted case), 0 OOM kills, 0 container restarts, and `/var/lib/go-judge` drains to `<= 32 MiB` within 60s (and until executed on a Docker-capable host, OOM resolution MUST be reported as unverified)
