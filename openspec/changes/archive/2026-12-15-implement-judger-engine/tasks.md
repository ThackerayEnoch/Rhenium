# Tasks: Implement `rhenium-judger` Stateless Judge Execution Engine and Real `go-judge` Integration

## 1. Batch 1: Cross-Crate Contracts, 7 Seeded Languages, `judge_case_mode`, Config Seams, and Monitor Fix

- [x] 1.1 Add database migration, 7 seeded languages, and `config/languages.toml`:
  - Create `db/migrations/0004_problem_judge_case_mode.sql` adding `judge_case_mode VARCHAR(16) NOT NULL DEFAULT 'fail_fast' CHECK (judge_case_mode IN ('fail_fast', 'all_cases'))` to `problem`.
  - Update `db/seed/001_init_rbac_languages.sql` to add `C++ 20` (`is_spj = TRUE`, `sort_order = 15`) and `Go` (`is_spj = FALSE`, `sort_order = 60`), bringing seeded languages from 5 to 7.
  - Create `config/languages.toml` with structured argv-array compile/run profiles and explicit ACM compensation for all 7 languages (`C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17`, `Rust`, `Go`), using the fixed non-interpolated `/bin/sh -c "javac -encoding UTF-8 Main.java && jar -J-Djava.io.tmpdir=. cf Main.jar *.class"` rule for Java 17 only.
  - Update `config/judger.example.toml` with optional `[server] node_id` documentation (no secrets).
- [x] 1.2 Extend `rhenium-core`, `rhenium-infra`, `rhenium-problem`, `rhenium-submission`, and `rhenium-monitor`:
  - Add `JudgeCaseMode` (`FailFast`, `AllCases`, `ToSchema`) and `#[serde(default)] pub judge_case_mode: JudgeCaseMode` on `InternalJudgeTask` in `backend/crates/rhenium-core/src/judge.rs` (re-exported from `rhenium-core/src/lib.rs`) with unit tests.
  - Extend `JudgerConfig` in `backend/crates/rhenium-infra/src/config.rs` with validated `node_id`, env-only redacted `internal_token` (`JUDGER_INTERNAL_TOKEN`, rejected in TOML), optional `languages_config` (`RHENIUM_LANGUAGES_CONFIG`), and redacted `Debug` output for `GoJudgeConfig`/`JudgerConfig`; add unit tests in `config_tests.rs`.
  - Expose `judge_case_mode` in `rhenium-problem` (`ProblemWrite` with `#[serde(default)]`, `ProblemDetailDto`, `AdminProblemDetailDto`, `catalog.rs`, `service.rs` bumping `judge_version` on change) and update problem tests.
  - Pass `p.judge_case_mode` through `TaskMetadata::load` / `into_task` in `backend/crates/rhenium-submission/src/submit/task.rs`.
  - Fix `parse_judger_metrics` in `backend/crates/rhenium-monitor/src/system/service.rs` to unwrap `ApiResponse`'s `data` object (while staying tolerant of flat JSON) and surface `active_tasks` / `go_judge_reachable`; add unit tests.
  - Register `JudgeCaseMode` in `backend/apps/rhenium-api/src/openapi.rs` if needed, append `db/migrations/0004_problem_judge_case_mode.sql` in `backend/apps/rhenium-api/tests/live_e2e.rs`, and run `./scripts/sync-contracts.sh`.

## 2. Batch 2: Stateless `rhenium-judger` Execution Engine, `go-judge` Integration, Tests, and Full Gates

- [x] 2.1 Wire workspace dependencies and implement core `rhenium-judger` modules:
  - Expose already-locked `sha2 = "0.10"` in `backend/Cargo.toml` `[workspace.dependencies]` and add existing workspace crates (`moka`, `toml`, `subtle`, `sha2`, `time`, `uuid`) to `backend/apps/rhenium-judger/Cargo.toml` (strictly zero `sqlx`, `redis`, or business domain crates; offline `Cargo.lock` edges only).
  - Implement `src/languages.rs` (TOML loader + `include_str!` embedded `config/languages.toml`, validation, ACM limit calculation, argv builders, unit tests).
  - Implement `src/sandbox/{protocol,files,mod}.rs` (`go-judge` REST DTOs, `X-Auth-Token`, `SandboxClient` trait, `HttpGoJudgeClient`, bounded LRU `RemoteFileCache`, RAII `RemoteFileGuard`, single-retry file-miss self-healing).
  - Implement `src/testcase.rs` (safe `StoragePaths::resolve_existing_file_within` reading, `<= 1 MiB` inline vs `> 1 MiB` LRU `fileId` transfer, size bounds) and `src/compare.rs` (single-pass `\r\n`/whitespace `AC`/`PE`/`WA` comparator with exhaustive unit tests).
- [x] 2.2 Implement SPJ/Interactive compilation cache, executors, MQ consumer, HTTP endpoints, and full verification:
  - Implement `src/spj.rs` (`moka` singleflight checker/interactor compilation cache with eviction cleanup and dry-run compile API).
  - Implement `src/executor/{default,spj,interactive,mod}.rs` (accurate `go-judge` status mapping, `OLE → RE("Output limit exceeded")`, pure `testlib.h` exit codes `0/1/2/SE`, interactive dual proxy `pipeMapping` with interactor-precedence verdict resolution, `fail_fast` vs `all_cases` bounded sub-concurrency, throttled `Progress`, interpreted languages skipping `Compiling`, and contract-compliant payload sanitization).
  - Implement `src/consumer.rs` (`judge.task` manual-ack consumer, `Semaphore(max_concurrency)`, poison-pill DLQ, bounded transient `go-judge` retry, confirm-ack `judge.result` publishing, graceful drain + cache cleanup) and `src/http.rs` (`/health`, enriched `/metrics/system` with zero-`unsafe` Linux `/proc/self/status` `VmRSS` & cached `go_judge_reachable`, fail-closed constant-time `X-Internal-Token` `/internal/compile-spj` & `/internal/compile-interactive`); wire everything in `src/main.rs`.
  - Add thorough unit and mock-`go-judge` integration tests (`tests/judger_engine.rs`) covering all 7 language command specs, `Default`/`SPJ`/`Interactive` verdicts, `fail_fast` vs `all_cases`, `OLE`/`MLE`/`TLE`/`RE`/`CE`/`SE`, `RemoteFileGuard` cleanup, `/metrics/system`, and `/internal/compile-*` auth (`503`/`401`/`200`).
  - Run all offline gates (`make fmt-check`, `CARGO_NET_OFFLINE=true make check`, all-targets/all-features Clippy `-D warnings`, `make openspec-validate`, `git diff --check`) and verify zero unexpected workspace drift.
