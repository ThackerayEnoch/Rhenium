# Tasks: Harden Contest Rejudge MQ Dispatch & Expand Canonical Language Catalog

## Block 1: Fully Non-Persistent Scoped Multi-Channel MQ, Managed Rejudge Dispatch, 12-Language Catalog & DB/Legacy Migration

- [x] **1.1 Split `mq.rs` into `mq/{mod.rs, batch.rs, tests.rs}`, disable all MQ persistence, and implement `MqBatchPublisher` (`rhenium-infra`)**
  - Refactor `backend/crates/rhenium-infra/src/mq.rs` (492 lines) into `mq/mod.rs`, `mq/batch.rs`, and `mq/tests.rs` (each `<= 300` lines, zero new Cargo dependencies).
  - Switch all 6 exchange/queue declarations in `declare_topology` to `durable: false` and switch `publish_properties()` to `.with_delivery_mode(1)` while keeping named topology, `mandatory: true`, `confirm_select`, manual acks, and DLQ args.
  - Implement `MqClient::open_batch_publisher` + `MqBatchPublisher` (up to 4 temporary `confirm_select` channels on the shared `Connection`, bounded 5s per-channel init timeout, isolated from resident `publish_channel`, handing each healthy channel to one dedicated worker task pulling 64-item chunks from a shared work queue so channel exhaustion exits cleanly without deadlock and each worker closes its channel within 500ms) and per-chunk pipelining (`64` items) with:
    - One shared absolute `PUBLISH_TIMEOUT` deadline covering both `basic_publish` and confirm draining;
    - Per-task `observed_at = Instant::now()` captured on resolution, `task_indices: HashMap<tokio::task::Id, usize>` for `JoinError` attribution, non-blocking `try_join_next_with_id` reap before `abort_all()`, and typed `BatchPublishError::{Encode, NotSent, Rejected, Unconfirmed}` distinguishing unsent (`delivery_uncertain = false`) from sent-unconfirmed (`delivery_uncertain = true`).
  - Add controlled-clock unit tests (on-time Ack with delayed reap, publish blocked to deadline + trailing `NotSent`, late Ack after deadline not counted as success, task panic mapped via `task_id`, mixed Ack/returned/Nack/encode error across `> 64` items, single-channel init hang isolation) + live RabbitMQ test + isolated cutover drill (`durable: true` -> non-empty DLQ archive receipt + targeted 6-object delete -> `durable: false` -> matched 12-language `durable: true` rollback with `0010` retained and `repair_language_history.py --rollback` executed, verifying old 7-language judgers are not opened to traffic, matched pair has zero 406 and executes new languages, and zero unrelated broker objects are deleted).
  - **Acceptance**: `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra --locked` and live MQ + cutover drill tests pass.

- [x] **1.2 Move rejudge commit + invalidation + concurrent 4-channel chunked dispatch into one managed task (`rhenium-submission`)**
  - Update `backend/crates/rhenium-submission/src/rejudge/service.rs` and `backend/crates/rhenium-submission/src/submit/service.rs`:
    - Deduplicate `(problem_id, contest_id, language_id)` tuples before `TaskMetadata::load`; move validated `Transaction<'static, Postgres>` and dispatch context into ONE `tokio::spawn` managed task **before** `tx.commit().await` (`tx.commit()` -> `invalidate_statistics()` -> `dispatch_batch()`).
    - Open ONE `MqBatchPublisher` (`targets.len().div_ceil(64).clamp(1, 4)` channels) for the entire rejudge operation; spawn one dedicated worker per healthy channel pulling `64`-item chunks from a shared work queue (`<= 4 × 64 = 256` tasks constructed on demand, never pre-cloning 5,000 payloads), each worker closing its channel within 500ms on fatal error or queue exhaustion, and letting the scheduler cleanly drain and compensate any remaining unpulled chunks if all channels fail mid-flight (still skipping Redis `Ok(false)` stale versions without counting them as failures).
    - Inside each chunk, run `cache.index_pending_submission` concurrently via `JoinSet`, skip `Ok(false)` stale versions without incrementing `failed_count`, publish via the worker's dedicated channel, and execute exact failure compensation (`SystemErrorRecord` with `delivery_uncertain` + CAS `UPDATE submission SET status = 10 WHERE id = $1 AND judge_version = $2 AND status = 5` handling CAS hit, CAS miss on `6/7`/terminal/newer version without overwrite, and DB error).
    - **Hard constraints**: ZERO new DB tables; ZERO changes to `backend/crates/rhenium-submission/src/consumer/{mod.rs, handler.rs}`.
  - Add tests covering:
    - Real `rejudge()` entry-point concurrency & exhaustion: (a) block channel #0's confirm and verify channels #1–#3 still publish concurrently and resident single-submit `publish_json` never borrows batch channels; (b) inject single-channel init hang; (c) 129 targets with only 1 initialized channel failing mid-way through chunk 1; (d) 4 channels all failing mid-flight with remaining chunks queued — asserting bounded completion (no hang), preserved Acks, attempted-unconfirmed marked `Unconfirmed`, unattempted marked `NotSent`, per-ID reconciliation, and Redis `Ok(false)` stale items not counted as failure;
    - Cancellation barriers: commit rollback (zero invalidation / zero publish), HTTP drop during commit receipt wait, drop during `invalidate_statistics`, drop during first chunk and mid-batch;
    - Mixed Redis `Ok(false)` stale / CAS miss / newer `judge_version` / DB compensation error accounting;
    - Isolated realistic **3,270** and **5,000** submission E2E timing benchmark with duplicated large `spj_code` and 50–100 testcases per problem, recording actual duration and verifying zero undispatched orphans (distinct from normally queued `Pending`).
  - **Acceptance**: `cargo test --manifest-path backend/Cargo.toml -p rhenium-submission --locked` and live DB/Redis/MQ tests pass with recorded benchmark timing and per-ID/version reconciliation.

- [x] **1.3 Expand canonical 12-language profiles in `config/languages.toml` and `rhenium-judger`**
  - Update `config/languages.toml` to define all 12 enabled languages (`C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`, `Python 3`, `Java 17`, `Rust`, `Go`) with explicit non-`-O2` vs `-O2` compile args and `is_spj = true` on all 6 C++ profiles.
  - Update `backend/apps/rhenium-judger/src/languages.rs` (`REQUIRED: [&str; 12]`) keeping exact canonical lookup (no runtime alias fallback).
  - Update `backend/apps/rhenium-judger/src/executor/dispatch.rs` to return `Some(format!("unsupported language: {}", task.language_name))` on missing language instead of `None`.
  - Update/add `rhenium-judger` tests covering all 12 profiles, `-O2` vs non-`-O2` compile argv, ACM limits, SPJ eligibility, and explicit unsupported-language diagnostics.
  - **Acceptance**: `cargo test --manifest-path backend/Cargo.toml -p rhenium-judger --locked` passes.

- [x] **1.4 Add guarded idempotent migration `0010_expand_language_catalog.sql`, sync seed/init SQL, and register in tests**
  - Create `db/migrations/0010_expand_language_catalog.sql`:
    - Pre-mutation effective-whitelist & actual-ID `contest_problem` intersection diff guard (`DO $$ ... $$`): permits ONLY the Owner-authorized (`e945`) restoration of pre-existing bindings on `C++ 17 With O2` and `C++ 20 With O2`; aborts cleanly with exact diff and zero writes if ANY other disabled language/alias would expand effective problem/contest/`(contest, problem)` permissions OR if ANY residual alias link in `problem_language`/`contest_language` lacks an already-present canonical link on that same entity.
    - Diff-guarded upsert/enable of all 12 canonical languages (reusing existing `C++ 17 With O2` / `C++ 20 With O2` IDs); single-pass residual alias cleanup (`submission.language_id` repoint, **pure duplicate `DELETE` only** on `problem_language` / `contest_language` — zero `INSERT`s, `UPDATE language SET is_enabled = FALSE WHERE id = alias_id AND is_enabled = TRUE`); diff-guarded `problem.spj_language` normalization + `judge_version` bump; conditional `cache_epoch` bumps only when rows actually changed.
    - **Hard constraint**: Never execute `INSERT` into `problem_language` or `contest_language`.
  - Sync `db/seed/001_init_rbac_languages.sql` and `db/DB_init.sql` (including `schema_migrations` version 10); register `0010_expand_language_catalog.sql` in `backend/apps/rhenium-api/tests/live_e2e.rs` (479 lines, +1/-0) and update backend tests asserting 7 languages.
  - Add isolated PostgreSQL migration tests covering: fresh seeded DB, restricted Python-only problem / C-only contest / unlinked problem, authorized pre-existing disabled `C++ 17 With O2` & `C++ 20 With O2` bindings, **problem-has-enabled-alias + contest-has-enabled-canonical ID mismatch (verifies clean abort with diff & zero writes)**, **coexisting alias + canonical on same entity (pure duplicate delete, zero inserts)**, unauthorized disabled alias binding (aborts with zero writes), legacy `spj_language`, and **second idempotent run verifying zero row/timestamp/version/epoch changes**.
  - **Acceptance**: All workspace Rust checks pass (`make fmt-check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `make verify-contracts`) and isolated migration tests pass.

- [x] **1.5 Update `db/legacy-migration/migrate_mysql_to_pg.py` and add standalone offline repair script `db/legacy-migration/repair_language_history.py`**
  - Update `DEFAULT_LANG_NAME_ALIASES` and `DEFAULT_SPJ_LANG_ALIASES` in `migrate_mysql_to_pg.py` to match the unified 12-language alias table (including compact/whitespace variants) and add a fail-fast preflight verifying all 12 canonical languages exist and are enabled in PostgreSQL.
  - Create sibling script `db/legacy-migration/repair_language_history.py`: connects read-only to legacy MySQL and matches migrated PG rows by stable ID + verification fields to separate previously merged `C++` / `C++ With O2` / `C++ 17` and `C` / `C With O2` submissions, problem/contest language sets, and `spj_language`; supports `--dry-run`, `--apply --manifest-out <path>` (reversible rollback manifest), `--rollback <manifest>`, and emits an explicit missing-source/ambiguous report without guessing.
  - Add Python fixture tests covering: merged-ID legacy fixtures (`C++` + `C++ With O2` -> same PG ID), disabled `With O2`, `spj_language`, `Unknown`, missing/ambiguous source isolation, parity between fresh import and offline repair, idempotent second run, and rollback verification.
  - **Acceptance**: `python3 -m py_compile db/legacy-migration/migrate_mysql_to_pg.py db/legacy-migration/repair_language_history.py` and Python test suite pass.

## Block 2: Classic Frontend Friendly Language Display (`C++` / `C`) & Default Selection

- [x] **2.1 Add shared `formatLanguageName` helper and wire across all 7 Classic UI surfaces**
  - Create `frontend/src/features/submissions/languageDisplay.ts` mapping `C++ 11 -> C++`, `C++ 11 With O2 -> C++ With O2`, `C 11 -> C`, `C 11 With O2 -> C With O2`, passing all other names through verbatim.
  - Update `ProblemSubmission.vue` (formatted labels + default selection `C++ 11` -> `C++ 17` -> first available), `StatusIndex.vue`, `StatusDetail.vue`, `ProblemEdit.vue` (**must remain `<= 500` lines**; extract checkbox group if needed), `ProblemJudgeSettings.vue` (formatted label with canonical `option-value="name"`), `ContestForm.vue`, and `DashboardTrends.vue`.
  - **Acceptance**: All 7 surfaces render friendly labels while preserving canonical backend values and lossless historical language names; every modified file is `<= 500` lines.

- [x] **2.2 Add Vitest coverage and run frontend verification gates**
  - Add targeted Vitest unit tests covering `formatLanguageName`, `ProblemSubmission.vue` default `C++ 11` selection and formatted labels, `ProblemJudgeSettings.vue` canonical SPJ value emission, and `StatusIndex.vue` / `StatusDetail.vue` friendly + lossless legacy rendering.
  - Run `cd frontend && pnpm run check`, targeted Vitest suites, and full `pnpm run test` (reporting the 2 pre-existing unrelated `frontend/src/app/App.test.ts` baseline failures separately).
  - **Acceptance**: `pnpm run check` passes with zero errors; all new and touched Vitest tests pass; no new regressions introduced.

## Verification Commands & Known Baseline Debt

- **OpenSpec**: `make openspec-validate`
- **Backend**:
  - `make fmt-check`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`
  - `cargo test --manifest-path backend/Cargo.toml --workspace --locked`
  - `make verify-contracts`
  - Live integration tests (DB + Redis + RabbitMQ): `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra -- --ignored`, `cargo test --manifest-path backend/Cargo.toml -p rhenium-submission -- --ignored`, `cargo test --manifest-path backend/Cargo.toml -p rhenium-api --test live_e2e -- --ignored`
- **Legacy migration & offline repair scripts**: `python3 -m py_compile db/legacy-migration/migrate_mysql_to_pg.py db/legacy-migration/repair_language_history.py` + Python fixture test command
- **Frontend**: `cd frontend && pnpm run check && pnpm run test`
- **Known baseline debt (tracked separately, do not misreport as full green)**:
  - `frontend/src/app/App.test.ts` (2 pre-existing Vitest failures: login-wall redirect vs `.layout-main`).
  - Playwright E2E baseline (27 pre-existing failures outside this change).
  - `db/legacy-migration/migrate_mysql_to_pg.py` (2,225 lines pre-existing offline Python migration tool; new repair logic lives in sibling `repair_language_history.py`).
