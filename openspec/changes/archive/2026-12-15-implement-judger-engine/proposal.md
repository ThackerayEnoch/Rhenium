# Proposal: Implement `rhenium-judger` Stateless Judge Execution Engine and Real `go-judge` Integration

## Why

All seven API-side steps of Rhenium (`rhenium-core`, `rhenium-infra`, `rhenium-auth`, `rhenium-user`, `rhenium-problem`, `rhenium-contest`, `rhenium-submission`, `rhenium-monitor`, and runtime E2E) are complete and verified, yet `rhenium-judger` remains a minimal skeleton that connects to RabbitMQ without consuming `judge.task` or executing code against `go-judge`. As a result:

1. Submitted solutions remain stuck in `Pending (5)` until a real stateless judger consumes `judge.task`, compiles and runs code in `go-judge`, and publishes `Started` / `Progress` / `Finished` callbacks to `judge.result`.
2. Problems currently cannot choose between ACM short-circuit execution (`fail_fast`) and full-testcase execution (`all_cases`), and the seeded language catalog lacks `C++ 20` and `Go` as well as structured ACM language runtime/compensation profiles.
3. The internal dry-run endpoints (`/internal/compile-spj`, `/internal/compile-interactive`) are unauthenticated placeholders, `/metrics/system` omits the fields already expected by `rhenium-monitor` (`max_concurrency`, `uptime_secs`, `memory_used_mb`), and `rhenium-monitor`'s `parse_judger_metrics` reads root JSON fields without unwrapping `ApiResponse`'s `data` envelope.

Completing Step 8 closes the full submission-to-verdict loop end-to-end while keeping `rhenium-judger` strictly stateless and deferring production `go-judge` container isolation hardening to dedicated Step 8.5.

## What Changes

1. **Problem Case Mode, 7 Seeded Languages, and Cross-Crate Contract Extensions (Batch 1)**:
   - Add migration `db/migrations/0004_problem_judge_case_mode.sql` introducing `problem.judge_case_mode VARCHAR(16) NOT NULL DEFAULT 'fail_fast' CHECK (judge_case_mode IN ('fail_fast', 'all_cases'))`.
   - Extend `db/seed/001_init_rbac_languages.sql` from 5 to **7** seeded languages by adding `C++ 20` (`is_spj = TRUE`) and `Go` (`is_spj = FALSE`).
   - Add `JudgeCaseMode` (`FailFast`, `AllCases`) in `rhenium-core` and attach `#[serde(default)] pub judge_case_mode: JudgeCaseMode` to `InternalJudgeTask`.
   - Expose `judge_case_mode` in `rhenium-problem` (`ProblemWrite` with default `fail_fast`, `ProblemDetailDto`, `AdminProblemDetailDto`, and atomic `judge_version` bump on change) and pass it through `rhenium-submission`'s `TaskMetadata`.
   - Extend `JudgerConfig` in `rhenium-infra` with `node_id` (TOML `[server] node_id` / env `JUDGER_NODE_ID`), env-only redacted `internal_token` (`JUDGER_INTERNAL_TOKEN`, rejected in TOML), and optional `languages_config` path (`RHENIUM_LANGUAGES_CONFIG`).
   - Add `config/languages.toml` defining structured argv-array profiles and explicit ACM time/memory compensation for all 7 languages (`C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17`, `Rust`, `Go`), and update `config/judger.example.toml`.
   - Fix `rhenium-monitor/src/system/service.rs::parse_judger_metrics` to unwrap `ApiResponse`'s `data` envelope (while remaining tolerant of flat payloads) and forward `active_tasks` / `go_judge_reachable`.
   - Synchronize `contracts/openapi.json`, `frontend/src/api/generated/schema.d.ts`, and `backend/apps/rhenium-api/tests/live_e2e.rs` (`0004` migration entry).

2. **Stateless `rhenium-judger` Execution Engine and `go-judge` Integration (Batch 2)**:
   - Implement structured language loader and ACM effective-limit calculator (`languages.rs`, embedding `config/languages.toml` as fallback).
   - Implement `SandboxClient` trait and `HttpGoJudgeClient` (`sandbox/{mod,protocol,files}.rs`) with `X-Auth-Token`, `POST /run`, `POST /file`, `DELETE /file/{id}`, `GET /version`, bounded in-process LRU `fileId` cache for `> 1 MiB` inputs, single-retry cache self-healing on `go-judge` file miss, and RAII `RemoteFileGuard` for zero-leak cleanup.
   - Implement safe local testcase reader (`testcase.rs`) via `StoragePaths::resolve_existing_file_within` (zero testcase mount on `go-judge`, zero Redis caching) and single-pass `Default` comparator (`compare.rs`).
   - Implement on-demand `moka` singleflight SPJ/Interactive compiler cache (`spj.rs`) and three judge executors (`executor/{mod,default,spj,interactive}.rs`):
     - `Default`: single-pass whitespace-aware `AC`/`PE`/`WA` comparison and accurate `go-judge` status mapping (`OLE` → `RuntimeError("Output limit exceeded")`, never clobbering `MLE`/`TLE`/`SE` to `RE`).
     - `SPJ`: `copyOutCached` zero-host-disk user output transfer + pure `testlib.h`-compatible checker exit codes (`0=AC, 1=WA, 2=PE, >=3/signal=SE`) + sanitized `<= 1 KiB` `checker_message`.
     - `Interactive`: dual concurrent commands over distinct proxy pipes (`pipeMapping`, `proxy: true`, 32 MiB cap) with explicit interactor `WA`/`PE` taking precedence over user `SIGPIPE` or wall-clock termination.
     - `fail_fast` sequential short-circuit vs `all_cases` bounded sub-concurrency (`min(4, max_concurrency)`) with deterministic verdict aggregation, throttled `Progress` heartbeats, and interpreted languages (`Python 3`) advancing directly from `Pending` to `Judging`.
   - Implement RabbitMQ `judge.task` consumer (`consumer.rs`) with `Semaphore(max_concurrency)` backpressure, poison-pill DLQ rejection, bounded transient `go-judge` retries, graceful shutdown draining + remote cache cleanup, and confirm-acked `judge.result` publishing adhering to every `rhenium-submission` consumer invariant.
   - Implement `http.rs` serving `/health`, enriched `/metrics/system` (`available_sandbox_permits`, `max_concurrency`, `uptime_secs`, `memory_used_mb` via `/proc/self/status` with zero `unsafe`, `active_tasks`, `go_judge_reachable`), and constant-time `X-Internal-Token`-guarded `POST /internal/compile-spj` and `POST /internal/compile-interactive` (returning HTTP `503` when `JUDGER_INTERNAL_TOKEN` is unset).

## Impact

- **Affected Crates**: `rhenium-core`, `rhenium-infra`, `rhenium-problem`, `rhenium-submission`, `rhenium-monitor`, `rhenium-api` (OpenAPI/schema/live E2E migration list), `rhenium-judger`.
- **Affected DB / Seed / Config**: `db/migrations/0004_problem_judge_case_mode.sql`, `db/seed/001_init_rbac_languages.sql`, `config/languages.toml`, `config/judger.example.toml`.
- **Affected Contracts**: Zero new HTTP endpoints on `rhenium-api` (87 paths / 108 operations unchanged); `ProblemWrite`, `ProblemDetailDto`, and `AdminProblemDetailDto` gain `judge_case_mode` (`JudgeCaseMode`).
- **Dependencies**: Zero new crates fetched from network; exposes existing locked `sha2 = "0.10"` in `[workspace.dependencies]` and wires existing workspace crates (`moka`, `toml`, `subtle`, `sha2`, `time`, `uuid`) into `rhenium-judger`. `rhenium-judger` remains strictly free of `sqlx`, `redis`, and business domain crates.
- **Security Scope Boundary**: Production `go-judge` container isolation hardening (removing `privileged: true`, seccomp/capabilities, adversarial escape testing) is explicitly deferred to Step 8.5; Step 8 does not modify production Compose security flags.
