# Design: `rhenium-judger` Stateless Judge Execution Engine and Real `go-judge` Integration

## 1. Context & Architectural Boundaries

`rhenium-judger` is a stateless worker process that bridges RabbitMQ (`judge.task` → `judge.result`) and the `go-judge` sandbox HTTP API. It MUST NEVER depend on PostgreSQL (`sqlx`), Redis (`redis`), or business-domain crates (`rhenium-auth`, `rhenium-user`, `rhenium-problem`, `rhenium-contest`, `rhenium-submission`, `rhenium-monitor`).

All testcase files reside on `rhenium-judger`'s local storage (`DATA_DIR/judge/testcase/problem_{id}/`) and are read strictly through `rhenium_infra::storage::resolve_existing_file_within` (rejecting path traversal and symlinks). `go-judge` mounts **no** testcase volume.

```text
rhenium-api ──(judge.task)──▶ rhenium-judger ──(POST /run, POST/DELETE /file)──▶ go-judge
     ▲                              │
     └──────(judge.result)──────────┘
     └──(GET /health, /metrics/system, POST /internal/compile-*)──▶ rhenium-judger
```

## 2. Cross-Crate Contract & Configuration Decisions

### D1. Problem-Level `JudgeCaseMode` (`0004_problem_judge_case_mode.sql`)
- Migration `db/migrations/0004_problem_judge_case_mode.sql`:
  ```sql
  ALTER TABLE problem
      ADD COLUMN judge_case_mode VARCHAR(16) NOT NULL DEFAULT 'fail_fast'
      CHECK (judge_case_mode IN ('fail_fast', 'all_cases'));
  ```
- `rhenium-core/src/judge.rs`:
  ```rust
  #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum JudgeCaseMode {
      #[default]
      FailFast,
      AllCases,
  }
  ```
  - Provide `as_str(&self) -> &'static str` (`"fail_fast"` / `"all_cases"`) and `parse(raw: &str) -> Option<Self>`.
  - Add `#[serde(default)] pub judge_case_mode: JudgeCaseMode` to `InternalJudgeTask` (backward-compatible JSON default `fail_fast`).
- `rhenium-problem`:
  - `ProblemWrite` gains `#[serde(default)] pub judge_case_mode: JudgeCaseMode` (backward-compatible for callers omitting the field).
  - `ProblemDetailDto` (and flattened `AdminProblemDetailDto`) exposes `pub judge_case_mode: JudgeCaseMode`.
  - `PUT /api/admin/problems/{id}` increments `problem.judge_version` whenever `judge_case_mode` changes (`judge_case_mode IS DISTINCT FROM $...`), matching `judge_configuration_changed()`.
- `rhenium-submission`:
  - `TaskMetadata::load` selects `p.judge_case_mode` and parses it into `InternalJudgeTask.judge_case_mode`.
- `backend/apps/rhenium-api/tests/live_e2e.rs`:
  - Append `"db/migrations/0004_problem_judge_case_mode.sql"` immediately after `0003_submission_intermediate_idx.sql` in `Fixture::prepare`.

### D2. Seven Seeded Languages & Externalized `config/languages.toml`
- `db/seed/001_init_rbac_languages.sql` seeds **7** languages (`ON CONFLICT (name) DO NOTHING`):
  1. `C++ 17` (`is_spj = TRUE`, `sort_order = 10`)
  2. `C++ 20` (`is_spj = TRUE`, `sort_order = 15`, `GCC g++ 20 (-O2)`)
  3. `C 11` (`is_spj = FALSE`, `sort_order = 20`)
  4. `Python 3` (`is_spj = FALSE`, `sort_order = 30`)
  5. `Java 17` (`is_spj = FALSE`, `sort_order = 40`)
  6. `Rust` (`is_spj = FALSE`, `sort_order = 50`)
  7. `Go` (`is_spj = FALSE`, `sort_order = 60`, `Go toolchain`)
- `config/languages.toml` defines structured `[[languages]]` entries (validated with `#[serde(deny_unknown_fields)]`), embedded into `rhenium-judger` via `include_str!` as default and overridable at runtime via `RHENIUM_LANGUAGES_CONFIG`:
  - Fields per language:
    - `name: String` (matches `language.name` in PostgreSQL)
    - `is_spj: bool`
    - `src_name: String` (`main.cpp`, `main.c`, `main.py`, `Main.java`, `main.rs`, `main.go`)
    - `exe_name: Option<String>` (`main`, `Main.jar`, `None` for Python 3)
    - `compile: Option<CompileProfile>`:
      - `args: Vec<String>` (pure argv array; **only** `Java 17` uses constant non-interpolated `["/bin/sh", "-c", "javac -encoding UTF-8 Main.java && jar -J-Djava.io.tmpdir=. cf Main.jar *.class"]` to bundle inner classes `Main$Node.class` into a single `Main.jar` `fileId` without cross-tmpfs `Files.move` `EPERM`; all other compiled languages invoke their compiler binary directly with zero shell)
      - `env: Vec<String>`
      - `cpu_limit_ms: u64` (default 10_000; 15_000 for Rust/Go/Java)
      - `clock_limit_ms: u64` (default 20_000; 30_000 for Rust/Go/Java)
      - `memory_limit_mb: u64` (default 512; 1024 for Rust/Java/Go)
      - `proc_limit: u64` (default 64)
      - `output_limit_bytes: usize` (default 16_384 for compiler stdout/stderr)
    - `run: RunProfile`:
      - `args: Vec<String>` (e.g. `["./main"]`, `["/usr/bin/python3", "main.py"]`, `["/usr/bin/java", "-XX:+UseSerialGC", "-Xmx{memory_mb}m", "-cp", "Main.jar", "Main"]` — where `{memory_mb}` is strictly an integer computed from effective memory limit, never user text)
      - `env: Vec<String>`
      - `time_multiplier: f64` (`>= 1.0`, finite)
      - `time_extra_ms: u64`
      - `memory_multiplier: f64` (`>= 1.0`, finite)
      - `memory_extra_mb: u64`
      - `proc_limit: u64` (`>= 1`)
  - Default ACM compensation parameters:
    - `C++ 17` / `C++ 20` / `C 11` / `Rust`: `time_multiplier = 1.0, time_extra_ms = 0, memory_multiplier = 1.0, memory_extra_mb = 0, proc_limit = 32`
    - `Go`: `time_multiplier = 1.0, time_extra_ms = 0, memory_multiplier = 1.0, memory_extra_mb = 64, proc_limit = 64`, compile uses `-p=1`, `proc_limit = 128`, `GOMAXPROCS=2` (and run sets `GOMAXPROCS=1`) alongside `CGO_ENABLED=0`, `GOCACHE=/tmp/gocache`, `GOPATH=/tmp/gopath` so multi-core hosts do not exhaust sandbox `proc_limit`
    - `Java 17`: `time_multiplier = 2.0, time_extra_ms = 0, memory_multiplier = 2.0, memory_extra_mb = 64, proc_limit = 64`
    - `Python 3`: `time_multiplier = 3.0, time_extra_ms = 0, memory_multiplier = 1.0, memory_extra_mb = 64, proc_limit = 32`
  - Effective limit formula:
    - `effective_time_ms = ((base_time_ms as f64) * time_multiplier).ceil() as u64 + time_extra_ms`
    - `clock_limit_ms = effective_time_ms.saturating_mul(2).max(effective_time_ms + 1_000)`
    - `effective_memory_mb = ((base_memory_mb as f64) * memory_multiplier).ceil() as u64 + memory_extra_mb`
    - `effective_memory_bytes = effective_memory_mb * 1024 * 1024`
    - `effective_stack_bytes = (stack_limit_mb as u64) * 1024 * 1024` (clamped `<= effective_memory_bytes`)

### D3. `JudgerConfig` Extensions & `rhenium-monitor` Envelope Fix
- `rhenium-infra/src/config.rs` (`JudgerConfig`):
  - `node_id: String`: `[server] node_id` in `config/judger.example.toml`, overridden by `JUDGER_NODE_ID`, default `"rhenium-judger"`; validated non-empty, `<= 64` chars, no `\0` or control chars.
  - `internal_token: Option<String>`: **environment-only** (`JUDGER_INTERNAL_TOKEN`, trimmed non-empty → `Some(...)`, blank/unset → `None`). Rejected if present in TOML (`deny_unknown_fields`). `Debug` implementation on `JudgerConfig` MUST redact `internal_token` and `go_judge.token` as `"[REDACTED]"`.
  - `languages_config: Option<PathBuf>`: optional path from env `RHENIUM_LANGUAGES_CONFIG` (validated valid UTF-8, non-empty, no `\0`).
- `rhenium-monitor/src/system/service.rs`:
  - Update `parse_judger_metrics` to unwrap `let payload = value.get("data").filter(|v| v.is_object()).unwrap_or(value);` so it parses both `ApiResponse<T>` envelopes returned by `rhenium-judger` and flat test payloads, and include numeric `active_tasks` and boolean `go_judge_reachable` in `extra_metrics` alongside `max_concurrency`, `cpu_percent`, `memory_used_mb`, and `uptime_secs`.

## 3. Deep Module Structure of `rhenium-judger`

Every source file stays focused and concise (target `<= 300` lines):

| Module | Responsibility |
|---|---|
| `src/languages.rs` | TOML schema, embedded default + `RHENIUM_LANGUAGES_CONFIG` loader, startup validation, `EffectiveLimits`, compile/run command builders |
| `src/sandbox/protocol.rs` | `go-judge` `/run` request/response DTOs (`RunRequest`, `Cmd`, `File`, `PipeMap`, `RunResult`, `SandboxStatus`), `X-Auth-Token` header handling |
| `src/sandbox/files.rs` | Bounded in-process LRU `RemoteFileCache` (`> 1 MiB` input files, max entries 256 / max bytes 256 MiB) + `RemoteFileGuard` (explicit async `cleanup()` + `Drop` fallback spawning `DELETE /file/{id}`) |
| `src/sandbox/mod.rs` | `SandboxClient` trait (`run`, `upload_file`, `delete_file`, `ping_version`) + `HttpGoJudgeClient` with bounded timeouts and 404/file-miss single retry |
| `src/testcase.rs` | Safe local file reader using `StoragePaths::problem_testcase_dir` + `resolve_existing_file_within`; enforces single-file size cap (`64 MiB` input / `64 MiB` answer); routes inputs `<= 1 MiB` inline (`MemoryFile`) and `> 1 MiB` via `RemoteFileCache` |
| `src/compare.rs` | Single-pass `Default` comparator normalizing `\r\n` → `\n`: exact match → `AC`; stripped-trailing-spaces-per-line & trailing-blank-lines match (`remove_end_blank = true`) → `AC`, else when whitespace-collapsed tokens match → `PE`, else → `WA` |
| `src/spj.rs` | `moka::future::Cache` singleflight compiler cache keyed by `(problem_id, problem_judge_version, judge_mode, sha256(spj_code), spj_language)` (`max_capacity = 128`, TTL 1h, eviction listener triggers `DELETE /file/{id}`); exposes `compile_checker_dry_run` for `/internal/compile-*` |
| `src/executor/mod.rs` | `JudgeExecutor` orchestrating compile → `fail_fast` / `all_cases` scheduling → throttled `Progress` reporting → deterministic verdict aggregation and payload sanitization |
| `src/executor/default.rs` | Default testcase runner + `go-judge` status-to-`JudgeStatus` mapper |
| `src/executor/spj.rs` | SPJ runner: user execution with `copyOutCached: ["stdout"]` → `RemoteFileGuard` → checker execution (`in`, `out`, `ans`) → `testlib.h` exit-code classification |
| `src/executor/interactive.rs` | Interactive runner: single `/run` with `[user_cmd, interactor_cmd]` and dual `pipeMapping` (`proxy: true`, distinct names, 32 MiB pipe cap) → interactor-precedence verdict resolution |
| `src/consumer.rs` | RabbitMQ `judge.task` consumer loop (`Semaphore(max_concurrency)`, poison-pill DLQ rejection, bounded transient `go-judge` retry, confirm-ack `judge.result` publisher, graceful drain) |
| `src/http.rs` | Axum router: `GET /health`, `GET /metrics/system` (Linux `/proc/self/status` `VmRSS` parser with zero `unsafe`), constant-time `X-Internal-Token` auth for `POST /internal/compile-spj` and `POST /internal/compile-interactive` |
| `src/main.rs` | Config loading, `LanguagesRegistry`, `HttpGoJudgeClient`, `MqClient`, `JudgeExecutor`, background consumer task, Axum server, and coordinated graceful shutdown |

## 4. Verdict Mapping, Sanitization, and Edge-Case Rules

### D4. `go-judge` Status Mapping (Fixing Legacy Java Bugs)
1. Check `go-judge` `RunResult.status` FIRST — never overwrite `MLE`/`TLE`/`SE` with `RE` when `exit_status != 0`:
   - `Time Limit Exceeded` → `JudgeStatus::TimeLimitExceeded` (`1`)
   - `Memory Limit Exceeded` → `JudgeStatus::MemoryLimitExceeded` (`2`)
   - `Output Limit Exceeded` → `JudgeStatus::RuntimeError` (`3`), `checker_message = Some("Output limit exceeded")`
   - `Signalled` / `Nonzero Exit Status` → `JudgeStatus::RuntimeError` (`3`)
   - `Internal Error` / `File Error` / unknown → `JudgeStatus::SystemError` (`4`)
   - `Accepted` → proceed to output comparison (`Default`) or checker (`SPJ`) / interactor (`Interactive`).
2. Metrics extraction:
   - `time_ms = (result.time / 1_000_000)` clamped to `i32::MAX`, non-negative.
   - `memory_kb = (result.memory / 1024)` clamped to `i32::MAX`, non-negative.
3. SPJ exit code protocol (pure `testlib.h`-compatible; **no HOJ legacy codes**):
   - Checker `status == Accepted` (`exit_status == 0`) → `JudgeStatus::Accepted`
   - Checker `status == Nonzero Exit Status` & `exit_status == 1` → `JudgeStatus::WrongAnswer`
   - Checker `status == Nonzero Exit Status` & `exit_status == 2` → `JudgeStatus::PresentationError`
   - Checker `exit_status >= 3`, `Signalled`, `TLE`, `MLE`, `OLE`, `Internal Error`, or `File Error` → `JudgeStatus::SystemError`
   - Checker `stderr` sanitized (strip `\0`) and truncated on UTF-8 char boundary to `<= 1_024` bytes → `checker_message`.
   - Checker limits: `cpu_limit = max(5s, user_cpu * 2)`, `clock_limit = max(10s, checker_cpu * 2)`, `memory_limit = 512 MiB`, `proc_limit = 32`.
4. Interactive dual-pipe protocol:
   - Single `/run` request with `cmd[0] = user`, `cmd[1] = interactor`, and two `pipeMapping` entries:
     - `{ in: { index: 0, fd: 1 }, out: { index: 1, fd: 0 }, name: "user_to_interactor", max: 33_554_432, proxy: true }`
     - `{ in: { index: 1, fd: 1 }, out: { index: 0, fd: 0 }, name: "interactor_to_user", max: 33_554_432, proxy: true }`
   - Interactor receives `in` (testcase input) and `ans` (reference output, if present) as `copyIn` files and `args = ["./interactor", "in", "ans"]` (or `["./interactor", "in", "out", "ans"]` where `out` is optional/empty; specifically `["./interactor", "in", "ans"]` — documented clearly and matched in tests). Wait: standard `testlib.h` `registerInteraction(argc, argv)` reads `argv[1] = inf` (`in`), `argv[2] = ouf` (not used or log), optional `argv[3] = ans`! Let's pass `["./interactor", "in", "ans"]`? No — in standard `testlib.h`, `registerInteraction(argc, argv)` takes `argv[1] = inf`, `argv[2] = ouf` (output/report file), `argv[3] = ans` (optional answer file)! Passing `copyIn: { "in": ..., "ans": ... }` and `args = ["./interactor", "in", "tout", "ans"]` (writing optional `tout` or ignoring it while reading `stderr`) makes real `testlib.h` interactors work out of the box AND simple C++ interactors work by reading `argv[1]` (`in`) / `argv[3]` (`ans`)!
   - Verdict resolution order:
     1. If interactor terminated with `Nonzero Exit Status` and `exit_status == 1` → `WrongAnswer` (takes precedence over user `SIGPIPE(13)` or wall-clock kill).
     2. If interactor terminated with `Nonzero Exit Status` and `exit_status == 2` → `PresentationError` (takes precedence over user `SIGPIPE(13)` or wall-clock kill).
     3. If interactor had any abnormal/sandbox error (`exit_status >= 3`, `Signalled`, `TLE`, `MLE`, `Internal Error`, `File Error`) → `SystemError`.
     4. Otherwise (interactor exited `0` / `Accepted`), evaluate user result via standard mapping (`TLE` / `MLE` / `OLE→RE` / `RE` / `SE` / `Accepted`).
5. `all_cases` deterministic final-verdict priority:
   `SystemError` > `RuntimeError` > `MemoryLimitExceeded` > `TimeLimitExceeded` > `WrongAnswer` > `PresentationError` > `Accepted`.
6. Output & contract sanitization (matching `rhenium-submission/src/consumer/handler.rs`):
   - Strip `\0` from `compile_output`, `error_message`, `checker_message`, and `judger_node`.
   - Truncate on valid UTF-8 boundary: `compile_output <= 16_384` bytes, `error_message <= 4_096` bytes, `checker_message <= 1_024` bytes.
   - `Finished` ALWAYS has `!status.is_intermediate() && status != JudgeStatus::SubmittedFailed`.
   - Compiled languages publish `Started(Compiling)` → `Progress(Judging, 0, total)` → throttled `Progress(Judging, passed, total)` (`>= 500ms` interval) → `Finished`.
   - Interpreted languages (`compile: None`, e.g., `Python 3`) publish `Started(Judging)` directly → throttled `Progress(Judging, passed, total)` → `Finished`.
   - `cases` sorted by `seq`, every `case_id > 0`, `seq >= 0`, `time_ms >= 0`, `memory_kb >= 0`, `!case.status.is_intermediate()`.

### D5. Internal Endpoints & Security Boundaries
- `POST /internal/compile-spj` and `POST /internal/compile-interactive`:
  - Request DTO: `{ code: String, language: String }` (`#[serde(deny_unknown_fields)]`, `code.len() <= 65_536`, non-empty, no `\0`; `language` must exist in `LanguagesRegistry` with `is_spj == true`).
  - Auth guard: requires `X-Internal-Token` header matching `JudgerConfig.internal_token` using `subtle::ConstantTimeEq`.
    - If `internal_token` is `None` → HTTP `503 Service Unavailable` (fail-closed; never runs unauthenticated).
    - If header missing or mismatch → HTTP `401 Unauthorized` (`ErrorCode::AuthUnauthorized`).
  - Response: `ApiResponse<DryRunCompileResult { ok: bool, compile_output: Option<String> }>`. Compiles via `go-judge` and immediately deletes the temporary compiled `fileId` via `RemoteFileGuard`.
- `GET /metrics/system`:
  - Returns `ApiResponse<JudgerMetrics>` containing:
    - `available_sandbox_permits: usize`
    - `max_concurrency: usize`
    - `active_tasks: usize`
    - `uptime_secs: u64`
    - `memory_used_mb: f64` (parsed from Linux `/proc/self/status` `VmRSS:` in pure safe Rust; `0.0` fallback on non-Linux)
    - `go_judge_reachable: bool` (cached 5s probe of `GET /version` with 1s timeout)
    - `node_id: String`
  - Does NOT leak `go_judge_token` or `internal_token`.

## 5. Security Deferral Boundary (Step 8 vs Step 8.5)

- **In Scope (Step 8)**: Safe local testcase path resolution, zero testcase volume mount on `go-judge`, zero Redis testcase caching, `X-Auth-Token` header forwarding to `go-judge`, fail-closed constant-time `JUDGER_INTERNAL_TOKEN`, token redaction in `Debug`/logs, bounded outputs/timeouts/concurrency, and local loopback (`127.0.0.1:5050`) dev `go-judge` live E2E verification.
- **Deferred to Step 8.5**: Production `go-judge` container isolation hardening (`deploy/compose.prod.yml` removal of `privileged: true`, seccomp/capabilities, network isolation, `-auth-token` prod wiring, and adversarial sandbox escape tests). Step 8 does not edit production Compose files.
