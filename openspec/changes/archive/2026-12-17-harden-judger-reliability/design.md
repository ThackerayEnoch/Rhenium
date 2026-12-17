# Design: rhenium-judger Reliability Hardening (Step 8.6)

## 1. Empirical Protocol Facts (`localhost/rhenium-go-judge:step85`)

Live probing against `criyle/go-judge` (`v1.14.2`, `ES_AUTH_TOKEN` + `ES_NO_FALLBACK=true`) established four protocol invariants that govern this design:

1. **Missing `fileId` on `/run` returns HTTP `404`**: When any `PreparedFile` (`files[0]`, `copyIn["in"]`, `copyIn["ans"]`, `copyIn["checker"]`, etc.) does not exist in `go-judge`, `POST /run` responds with HTTP `404 Not Found` and body `"file does not exist with id \"<id>\": file not found"`.
2. **Legitimate 0-byte stdout always returns a `fileId`**: Running `/bin/true` with `collector("stdout", ...)` and `copyOutCached: ["stdout?"]` returns HTTP `200`, `status: "Accepted"`, and `fileIds: {"stdout": "<id>"}`. `GET /file/<id>` requires `Authorization: Bearer <token>` and returns HTTP `200` with `0` bytes.
3. **Raw binary stdout round-trips losslessly**: `copyOutCached: ["stdout?"]` + `GET /file/<id>` preserves arbitrary non-UTF-8 / NUL bytes with zero JSON escaping expansion.
4. **`Output Limit Exceeded` still populates `fileIds["stdout"]`**: Exceeding the `stdout` collector cap returns HTTP `200`, `status: "Output Limit Exceeded"`, `fileIds: {"stdout": "<id>"}`, and `fileError: [{"name":"stdout","type":"CollectSizeExceeded","message":"Output Limit Exceeded"}]`. Therefore every executor using `copyOutCached` MUST bind a `RemoteFileGuard` to `stdout` before early-returning on non-`Accepted` verdicts so zero remote files leak.

## 2. Architecture & Deep-Module Decisions

### D1. Reference-Counted `RemoteFileCache` (`J-01`)
- File: `backend/apps/rhenium-judger/src/sandbox/files.rs`
- `CachedFile` stores `guard: Arc<RemoteFileGuard>` created via `RemoteFileGuard::new(client, id)`. Remove `RemoteFileGuard::borrowed`.
- `RemoteFileCache::get_or_upload(&self, bytes: &[u8]) -> SandboxResult<Arc<RemoteFileGuard>>` returns `Arc::clone(&entry.guard)`.
- On LRU eviction (`entries.len() > MAX_ENTRIES || bytes > MAX_BYTES`) and on `invalidate(&self, id: &str)`:
  - Remove the entry and update `state.bytes`, drop the mutex, then call `cleanup_if_unreferenced(entry.guard).await` (`if let Some(guard) = Arc::into_inner(guard) { guard.cleanup_best_effort().await; }`).
  - Active tasks holding clones keep the remote file alive; when the final `Arc` drops outside the cache, `RemoteFileGuard::drop` spawns best-effort `DELETE /file/{id}`.
- On shutdown `RemoteFileCache::cleanup(&self)`: drain all entries and await `cleanup_best_effort().await` on each guard (`Arc::into_inner` when unreferenced, or `guard.cleanup_best_effort().await` directly so explicit shutdown/test cleanup synchronously deletes every entry without relying on detached drop tasks).

### D2. Typed `SandboxError`, `FileError`, and `download_file` (`J-02`, `J-06`, `J-07`)
- Files: `backend/apps/rhenium-judger/src/sandbox/{mod.rs,protocol.rs}` (or split `sandbox/error.rs` / `sandbox/recovery.rs` if cohesive and keeps files `<= 300–500` lines).
- Add `SandboxErrorKind` enum:
  - `Transient`: HTTP send error, body chunk read I/O error (`read_limited`), timeout, HTTP `429` / `5xx`.
  - `MissingFile`: HTTP `404` on `/run` (parsing `file_id` from `"file does not exist with id \"<id>\""`) or HTTP `404` on `GET /file/{id}`.
  - `ResponseTooLarge`: `Content-Length` or streamed body exceeded `limit` in `read_limited` (non-retryable).
  - `InvalidResponse`: JSON parse error or missing required response field (non-retryable).
  - `ClientRejected`: non-404/non-429 `4xx` response (e.g., `400`, `401`, `403`; non-retryable).
  - `InvalidInput`: invalid `file_id`, semaphore closed, oversized testcase (`> MAX_BYTES`), config error (non-retryable).
- Add `FileError { name: String, kind: String, message: String }` and `#[serde(default)] pub file_error: Vec<FileError>` to `RunResult` in `sandbox/protocol.rs`.
- Extend `SandboxClient` trait:
  - All methods return `SandboxFuture<'a, T>` (`Result<T, SandboxError>`).
  - Add `download_file<'a>(&'a self, id: &'a str, max_bytes: usize) -> SandboxFuture<'a, Vec<u8>>`.
- `HttpGoJudgeClient::download_file(id, max_bytes)`:
  - Rejects `invalid_file_id(id)` -> `InvalidInput`.
  - Acquires permit, sends `GET {base_url}/file/{encoded_id}` with `self.request(...)` (`Authorization: Bearer <token>` when configured) and `.timeout(self.default_timeout)`.
  - Maps `404` -> `MissingFile { file_id: Some(id) }`, `429 | 5xx` -> `Transient`, other non-2xx -> `ClientRejected`.
  - Streams via `read_limited(response, max_bytes)` where chunk I/O errors map to `Transient` and size overflow maps to `ResponseTooLarge`.

### D3. Bounded One-Shot Remote Dependency Recovery & Checker TTL (`J-02`)
- Files: `backend/apps/rhenium-judger/src/sandbox/mod.rs` (or `recovery.rs`), `spj.rs`, `executor/{cases.rs,default.rs,spj.rs,interactive.rs}`.
- Lower `CheckerCache` TTL in `spj.rs` from `3600s` to `3000s` (50 minutes < `ES_FILE_TIMEOUT=1h`).
- Store `key: CheckerKey` inside `CompiledChecker` and expose `CheckerCache::invalidate(&self, checker: &CompiledChecker)` (removes the entry from Moka; eviction listener uses `Arc::into_inner` so active clones remain safe).
- Replace `run_with_cached_input` with `run_with_recovery` supporting all cached remote dependencies attached to a `/run` call:
  - `input` (`stdin` / `in` / `files[0]`) backed by `RemoteFileCache` + `input_bytes`.
  - `answer` (`ans`) backed by `RemoteFileCache` + `answer_bytes`.
  - Optional `checker` (`checker` / `interactor`) backed by `CheckerCache` + recompile metadata (`problem_id`, `judge_version`, `mode`, `code`, `language`, `languages`).
- Trigger conditions:
  1. `Err(SandboxError { kind: MissingFile, file_id, .. })` from `client.run(request)`.
  2. `Ok(results)` where any `RunResult` has `SandboxStatus::File`.
- Targeted resolution (strictly at most **1** retry):
  - If `MissingFile` carries an exact `file_id`, refresh the dependency matching that `file_id`.
  - Else if `RunResult.file_error` names failing entries (`"in"`, `"stdin"`, `"ans"`, `"checker"`, `"interactor"`), refresh matching dependencies.
  - Else (generic `File Error` with empty `file_error`), refresh all present recoverable remote dependencies in `request`.
  - Hold all newly uploaded/recompiled guards alive across the single retry call, rewrite matching `old_id -> new_id` across `cmd.files` and `cmd.copy_in`, and invoke `client.run(&retry).await` once.
  - If no recoverable dependency matched (e.g. non-cached file error), return the original error / `File Error` result without retrying.

### D4. Bounded Sliding-Window `all_cases` Scheduler (`J-03`)
- Files: `backend/apps/rhenium-judger/src/executor/{dispatch.rs,cases.rs}`.
- Wrap `InternalJudgeTask` in `Arc<InternalJudgeTask>` once at `execute` / `execute_with_outcome` entry.
- In `run_all_cases`:
  - `let concurrency = 4.min(self.max_concurrency).max(1);`
  - Sort `case_specs` by `seq` into an iterator.
  - Maintain a `JoinSet` with at most `concurrency` active tasks: seed up to `concurrency` tasks initially, and spawn one new task from the iterator each time `jobs.join_next_with_id().await` completes.
  - Each task receives `Arc::clone(&task)`, `run_command.clone()`, `checker.clone()`, and a single `InternalJudgeCaseSpec`, eliminating both `O(N^2)` task cloning and unbounded upfront spawning while preserving result sorting, `>= 500ms` throttled progress, and deterministic severity precedence (`SE > RE > MLE > TLE > WA > PE > AC`).

### D5. `default` Mode Option A & Strict Output Integrity (`J-04`, `J-06`)
- Files: `backend/apps/rhenium-judger/src/executor/{default.rs,spj.rs}`, `sandbox/mod.rs`.
- Constants:
  - `STDOUT_LIMIT: usize = 64 * 1024 * 1024` (64 MiB raw user stdout collector & `GET /file/{id}` ceiling).
  - `RUN_RESPONSE_LIMIT: usize = 4 * 1024 * 1024` (4 MiB JSON metadata ceiling for `POST /run`).
- `run_default` (Option A):
  - Set `files = [Some(input), Some(File::collector("stdout", STDOUT_LIMIT as i64)), Some(File::collector("stderr", 4096))]`, `copy_out = []`, `copy_out_cached = ["stdout?"]`.
  - Immediately wrap `stdout_id = result.file_ids.get("stdout").or_else(|| result.file_ids.get("stdout?")).cloned()` in `RemoteFileGuard::new(client.clone(), id)` before branching on `outcome.status`.
  - If `outcome.status != JudgeStatus::Accepted`, await `cleanup_warn(&mut stdout_guard)` and return `Ok(outcome)` (preserving `OLE -> RuntimeError + "Output limit exceeded"` and zero leaked files).
  - If `outcome.status == JudgeStatus::Accepted`, require `stdout_id` to be `Some(id)` (if `None`, return non-retryable sandbox failure -> `SystemError`); download raw bytes via `client.download_file(&id, STDOUT_LIMIT).await`, unconditionally await `cleanup_warn(&mut stdout_guard)` before returning errors, and run `compare(&bytes, expected, remove_end_blank)`.
- `run_spj` (`J-04`):
  - Keep `copy_out_cached = ["stdout?"]` and `RemoteFileGuard` cleanup before early-return on non-`Accepted`.
  - When `user_outcome.status == JudgeStatus::Accepted`, require `stdout_id` to be `Some(id)`; if `None`, return non-retryable sandbox failure (`SystemError`) instead of fabricating `File::inline("", "")`. Pass `("out", File::remote(stdout_id))` to checker.

### D6. Dynamic Per-Request HTTP Timeout (`J-05`)
- Files: `backend/apps/rhenium-judger/src/sandbox/mod.rs`, `languages.rs` (startup check).
- `HttpGoJudgeClient` stores `default_timeout: Duration` and builds `reqwest::Client` with `.connect_timeout(Duration::from_secs(1))` (no fixed short client-wide timeout that would undercut long requests).
- Validate `default_timeout >= Duration::from_secs(1)` in `HttpGoJudgeClient::new`.
- Expose pure helper `pub fn run_request_timeout(default_timeout: Duration, payload: &RunRequest) -> Duration`:
  - `max_clock_ns = payload.cmd.iter().filter_map(|cmd| cmd.clock_limit).max().unwrap_or(0)`
  - `budget = Duration::from_nanos(max_clock_ns).saturating_add(Duration::from_secs(30))`
  - Returns `default_timeout.max(budget)`.
- Apply `.timeout(run_request_timeout(self.default_timeout, payload))` on `POST /run`, `.timeout(self.default_timeout)` on `/file` upload/download/delete, and `.timeout(Duration::from_secs(1))` on `/version`.

### D7. Typed Execution Outcome & Retry Policy (`J-07`)
- Files: `backend/apps/rhenium-judger/src/executor/{mod.rs,dispatch.rs,cases.rs}`, `consumer.rs`.
- Add `pub struct ExecuteOutcome { pub result: InternalJudgeResult, pub retryable: bool }`.
- Add `JudgeExecutor::execute_with_outcome(&self, task: Arc<InternalJudgeTask>, node_id: &str, updates: mpsc::Sender<InternalJudgeResult>) -> ExecuteOutcome`, keeping `execute(task: InternalJudgeTask, ...)` as a thin wrapper returning `.result` for caller compatibility.
- Propagate `SandboxError::is_transient()` cleanly through `compile_source`, `CheckerCache::compile`, `run_case`, `fail_fast`, and `all_cases` (in `all_cases`, `retryable` is true iff a transient failure occurred and no non-transient failure occurred).
- `consumer.rs` calls `executor.execute_with_outcome(Arc::clone(&task), &node, updates_tx.clone()).await` and retries up to 2 times strictly when `outcome.retryable && outcome.result.status == JudgeStatus::SystemError` — zero string matching on `"go-judge transient"`.
