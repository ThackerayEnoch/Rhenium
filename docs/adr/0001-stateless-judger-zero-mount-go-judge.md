# ADR-0001: Stateless `rhenium-judger` with Zero-Mount `go-judge` Transfer and Structured Language Profiles

- **Status**: Accepted
- **Date**: 2026-12-15
- **Context**: Step 8 (`rhenium-judger` stateless judge execution engine and real `go-judge` integration)

## Context

The legacy Java `JudgeServer` coupled judge execution directly to PostgreSQL/Redis, mounted testcase directories into the sandbox container, wrote SPJ binaries and user outputs to shared host disk paths (causing `ETXTBSY` under concurrency), relied on shell-interpolated language commands and HOJ-specific SPJ exit codes (`100`/`101`/`102`/`103`), and suffered from status-overwrite bugs (`MLE`/`SE` clobbered to `RE`, interactive `SIGPIPE` misclassified as `RE`/`TLE`).

Rhenium's architecture mandates that `rhenium-judger` remain strictly stateless (no PostgreSQL, Redis, or business-domain crate dependencies) and cleanly separated from `go-judge`.

## Decisions

1. **Zero Testcase Volume Mount on `go-judge`**:
   - `go-judge` mounts no testcase volumes from the host.
   - `rhenium-judger` reads testcase files locally via `StoragePaths::resolve_existing_file_within` (rejecting path traversal and symlinks).
   - Input files `<= 1 MiB` are transmitted inline as `go-judge` `MemoryFile` entries.
   - Input files `> 1 MiB` are uploaded via `POST /file` and tracked in a bounded in-process LRU `fileId` cache (keyed by `(problem_id, problem_judge_version, file_name, sha256)`); eviction and shutdown issue `DELETE /file/{id}`. Testcase bytes are never stored in Redis.
   - SPJ user stdout is retained in `go-judge`'s memory store via `copyOutCached` and released by an RAII `RemoteFileGuard` (`DELETE /file/{id}`), producing zero host temporary files.

2. **Externalized Structured Language Profiles (`config/languages.toml`)**:
   - Runtime execution profiles for all 7 seeded languages (`C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17`, `Rust`, `Go`) live in `config/languages.toml` (overridable via `RHENIUM_LANGUAGES_CONFIG`, embedded via `include_str!` as fallback) rather than shell strings in PostgreSQL `language.compile_command`.
   - Commands are declared as structured argv arrays with explicit ACM per-language compensation (`time_multiplier`, `time_extra_ms`, `memory_multiplier`, `memory_extra_mb`, `proc_limit`).
   - **Java 17 Exception**: Because `go-judge` runs multiple `cmd[]` entries concurrently and `copyOutCached` does not expand `*.class` globs for user inner classes (`Main$Node.class`), only Java 17 compilation uses the fixed, non-interpolated command `["/bin/sh", "-c", "javac -encoding UTF-8 Main.java && jar -J-Djava.io.tmpdir=. cf Main.jar *.class"]` inside the compile sandbox (keeping `jar` temp files inside `/w` to avoid cross-tmpfs `copy_file_range` `EPERM`) to emit a single `Main.jar` `fileId`. All other 6 languages invoke compiler binaries directly without a shell.

3. **Pure `testlib.h`-Compatible SPJ and Interactive Protocol**:
   - HOJ legacy exit codes (`100`/`101`/`102`/`103`) are dropped.
   - SPJ checkers and interactive interactors follow standard exit semantics (`0 = Accepted`, `1 = WrongAnswer`, `2 = PresentationError`, `>= 3` or abnormal/sandbox error = `SystemError`), with `stderr` sanitized and truncated to `<= 1 KiB` as `checker_message`.
   - Checkers and interactors are compiled on demand inside `go-judge` using `moka` singleflight caching keyed by `(problem_id, problem_judge_version, judge_mode, sha256(spj_code), spj_language)`.
   - Interactive tasks use a single `/run` request with two concurrent commands linked by distinct proxy pipes (`pipeMapping`, `proxy: true`, 32 MiB cap). Explicit interactor `WrongAnswer`/`PresentationError` verdicts take precedence over subsequent user `SIGPIPE` or wall-clock termination.

4. **Problem-Level `judge_case_mode` and Existing 3-Intermediate-State Lifecycle**:
   - Problems choose `fail_fast` (default) or `all_cases` via `problem.judge_case_mode` (`0004_problem_judge_case_mode.sql`).
   - Backend submission status retains its 3 intermediate states (`Pending = 5`, `Compiling = 6`, `Judging = 7`) plus 10 terminal states; "Submitting" remains a frontend in-flight UI state and no extra "Waiting for callback" enum is added. Interpreted languages without a compilation phase advance directly from `Pending` to `Judging`.

5. **Security Boundary Deferral to Step 8.5**:
   - Step 8 enforces safe client/path/token boundaries (`X-Auth-Token` to `go-judge`, constant-time `JUDGER_INTERNAL_TOKEN` on `/internal/compile-*` failing closed with `503` when unset) and runs local dev `go-judge` E2E on loopback `127.0.0.1:5050` without altering production Compose security flags.
   - Production `go-judge` container isolation hardening (removing `privileged: true`, seccomp/capabilities, adversarial escape testing) is scoped to dedicated Step 8.5.

## Consequences

- **Positive**: `rhenium-judger` remains horizontally scalable and stateless; zero testcase exposure to untrusted containers; zero host temp-file leaks; deterministic verdict mapping eliminating legacy Java bugs.
- **Trade-offs**: Large testcases incur a one-time HTTP upload to `go-judge` per judger node per `judge_version` (mitigated by bounded LRU `fileId` caching); production `go-judge` sandboxing requires completing Step 8.5 before internet-facing deployment.
