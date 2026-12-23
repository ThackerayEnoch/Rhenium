## MODIFIED Requirements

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

## ADDED Requirements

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
