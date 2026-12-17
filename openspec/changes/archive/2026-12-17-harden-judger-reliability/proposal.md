# Change: Harden rhenium-judger Lifecycle, Self-Healing, and Boundary Reliability (Step 8.6)

## Why

A white-box reliability audit of `rhenium-judger` at `ebb7ff7` plus live protocol verification against `localhost/rhenium-go-judge:step85` uncovered seven real reliability/correctness defects (`J-01` through `J-07`) and three tightly coupled protocol boundaries:

1. **J-01 (P1)**: `RemoteFileCache` hands out non-owning `borrowed` guards while LRU eviction and `invalidate()` immediately `DELETE /file/{id}` on `go-judge`, breaking concurrent in-flight cases still referencing the evicted `fileId`.
2. **J-02 (P1) + Live Probe Discovery**: Remote file self-healing only inspected `stdin`/`in` and ignored `ans`, `checker`, and `interactor`. Furthermore, live probing proved that real `criyle/go-judge` returns **HTTP 404** (`"file does not exist with id \"<id>\": file not found"`) on `/run` for missing `fileId`s (not HTTP 200 `File Error`), `RunResult` did not deserialize `fileError`, and `CheckerCache` TTL (`3600s`) collided with `ES_FILE_TIMEOUT=1h` (`3600s`).
3. **J-03 (P1)**: `run_all_cases` cloned the entire `InternalJudgeTask` once per testcase (`O(N^2)` memory) and spawned all `N` futures before acquiring the `Semaphore(min(4, max_concurrency))`.
4. **J-04 (P1)**: `run_spj` (and similarly `run_default`) silently fell back to an empty output when `go-judge` omitted the expected `stdout` `fileId` on an `Accepted` run, blurring sandbox output loss with legitimate empty user output. Live probing confirmed `go-judge` always returns a valid `fileId` (0-byte payload on `GET /file/{id}`) for clean 0-byte stdout.
5. **J-05 (P2)**: Static `http_timeout_secs = 180` on `HttpGoJudgeClient` conflicts with ACM-compensated wall-clock limits (Python 30s → 180s wall clock; SPJ/Interactive checker → up to 360s) with zero scheduling/transfer margin.
6. **J-06 (P2, Option A)**: `run_default` inlined up to 64 MiB of stdout into the `/run` JSON response while `read_limited` capped the entire JSON HTTP body at 64 MiB (failing on JSON wrapper/escaping expansion and corrupting non-UTF-8 output).
7. **J-07 (P2)**: Transient retry in `consumer.rs` matched the `"go-judge transient"` substring inside `error_message`, missing HTTP response body read failures in `read_limited` and risking silent retry breakage if message text changes.

## What Changes

- **Reference-counted `RemoteFileCache` (`J-01`)**: Store `Arc<RemoteFileGuard>` in cache entries, remove `RemoteFileGuard::borrowed`, defer remote deletion on eviction/`invalidate()` until the last reference drops via `Arc::into_inner` + `Drop`, and preserve deterministic synchronous cleanup during shutdown `cleanup()`.
- **Structured `SandboxError`, `download_file`, and full dependency recovery (`J-02`, `J-06`, `J-07`)**:
  - Introduce typed `SandboxError` (`Transient`, `MissingFile`, `ResponseTooLarge`, `InvalidResponse`, `ClientRejected`, `InvalidInput`) and `FileError` on `RunResult`.
  - Parse missing `fileId` from real `go-judge` HTTP 404 `/run` responses as well as HTTP 200 `File Error` (`fileError`) results.
  - Add `SandboxClient::download_file(&self, id: &str, max_bytes: usize)` (`GET /file/{id}` with Bearer auth, raw bytes, `404 -> MissingFile`, chunk I/O errors `-> Transient`, overflow `-> ResponseTooLarge`).
  - Generalize bounded one-shot remote file recovery across `stdin`/`in`, `ans`, `checker`, and `interactor`, and lower `CheckerCache` TTL from `3600s` to `3000s` (50m) with explicit `CheckerCache::invalidate`.
- **`default` mode Option A & strict output integrity (`J-04`, `J-06`)**:
  - Switch `run_default` to `copy_out_cached: ["stdout?"]` + `download_file(id, 64 MiB)` + `RemoteFileGuard` cleanup on all exit paths (including `OLE`/`TLE`/`MLE`/`RE` and download error), decoupling raw stdout (`64 MiB`) from `/run` JSON response cap (`4 MiB`).
  - Remove silent empty-output fallback in `run_spj` and `run_default`: when `user_outcome.status == Accepted` and `fileIds` omits `stdout`, return `SystemError` (while valid 0-byte `fileId` continues to judge as legitimate empty output).
- **Bounded `O(N)` `all_cases` scheduler (`J-03`)**: Wrap `InternalJudgeTask` in `Arc<InternalJudgeTask>` and replace upfront `N`-task spawning in `run_all_cases` with a bounded sliding-window `JoinSet` capped at `min(4, max_concurrency)`.
- **Dynamic per-request HTTP timeout (`J-05`)**: Compute `/run` request timeout from `max(configured_http_timeout, max_cmd_clock_limit + 30s)` and validate timeout/language limits at startup.
- **Typed execution outcome & permanent regression tests (`J-07`)**: Return `ExecuteOutcome { result, retryable }` from `JudgeExecutor::execute_with_outcome`, drive consumer retries strictly from `retryable`, and add permanent regression tests covering all 7 findings plus live `go-judge` E2E verification.

## Impact

- **Scope**: Strictly contained within `backend/apps/rhenium-judger/` (zero DB migrations, zero OpenAPI/frontend contract changes, zero new external crates, zero changes to `Cargo.toml`/`Cargo.lock`).
- **Affected Spec**: `openspec/specs/judger-execution/spec.md`.
- **Non-Goals**: No changes to `rhenium-api`, PostgreSQL schema, RabbitMQ topology, or `deploy/compose.*.yml`.
