# Proposal: Harden Contest Rejudge MQ Dispatch & Expand Canonical Language Catalog

## Why

During a full-contest rejudge of 3,270 submissions (`contest_id = 2284`), three coupled production issues occurred:
1. **399 `SystemError` failures**: 383 historical submissions used `C++ 17 With O2` (`is_enabled = FALSE`, absent from `config/languages.toml`) and 16 SPJ submissions referenced `problem.spj_language = 'C++'` (not matching `C++ 17` / `C++ 20`). In addition, `C++ 11` was missing from the catalog, and non-`-O2` vs `With O2` variants of `C++ 11`, `C++ 17`, `C++ 20`, and `C 11` were conflated instead of being distinct selectable ordinary & SPJ languages.
2. **452 submissions permanently stranded in `Pending (5)`**: `POST /api/admin/rejudge` committed all 3,270 resets in PostgreSQL and then ran a strictly serial post-commit loop (`Redis Lua` + persistent fsynced `RabbitMQ basic_publish + confirm` one-by-one) inside the HTTP request handler. After 2,818 items (~30s), `governance_middleware`'s 30s HTTP request timeout cancelled the handler future mid-loop, leaving the tail 452 submissions committed as `Pending` with no RabbitMQ task ever published.
3. **100% disk write saturation (~70 MB/s)**: RabbitMQ judge topology and messages were durable/persistent (`durable = true`, `delivery_mode = 2`) with per-message synchronous broker confirm, serializing disk fsyncs during bulk rejudge while competing with PostgreSQL WAL and Redis AOF writes.

## What Changes

1. **Fully disable RabbitMQ persistence & add scoped multi-channel pipelined batch publishing (no new DB tables)**:
   - Switch all 6 RabbitMQ topology declarations (`rhenium.judge.exchange`, `judge.dlx`, `judge.task`, `judge.result`, `judge.task.dlq`, `judge.result.dlq`) to `durable: false` AND switch all published messages from `delivery_mode = 2` to `delivery_mode = 1` (non-persistent in-memory transit), while preserving the agreed named topology, plain JSON payloads, publisher confirms, manual consumer acks, and dead-letter routing.
   - Split `backend/crates/rhenium-infra/src/mq.rs` (492 lines) into `mq/{mod.rs, batch.rs, tests.rs}` and add a scoped **`MqBatchPublisher`** opened once per rejudge operation (up to 4 temporary `confirm_select` channels on the shared `Connection`, isolated from the resident single-submit `publish_channel`, closed together with bounded cleanup at operation end). Each healthy channel owns one dedicated worker task pulling 64-item chunks from a shared work queue (`<= 4 × 64 = 256` tasks constructed on demand); if all channels fail mid-flight, workers exit without deadlock and the scheduler compensates all remaining targets cleanly. Each chunk shares one absolute deadline across publish and confirm collection with exact `observed_at` timestamps, `task_id -> local_idx` mapping, and explicit `NotSent` vs `Unconfirmed` attribution using pure Tokio (`JoinSet`, zero new crate dependencies).
   - Optimize `POST /api/admin/rejudge` without adding any database table: deduplicate `TaskMetadata::load` by `(problem_id, contest_id, language_id)` and move the validated PostgreSQL transaction, cache invalidation, and concurrent multi-channel batch dispatch into ONE `tokio::spawn` managed task **before** calling `tx.commit().await` (closing the commit/invalidation/dispatch HTTP cancellation window while documenting abrupt process-crash recovery boundaries honestly).
   - **Explicitly preserve** existing `judge.result` consumer `Progress` status advancement (`status <= $3`) and PostgreSQL update behavior untouched per Owner decision (`91b57f6d`).

2. **Expand canonical 12-language catalog, guarded idempotent `0010` migration, historical MySQL migration/repair scripts, and Classic frontend display**:
   - Expand `config/languages.toml`, `rhenium-judger`'s `LanguagesRegistry`, `db/seed/001_init_rbac_languages.sql`, `db/DB_init.sql`, and new idempotent migration `db/migrations/0010_expand_language_catalog.sql` to define **12 enabled canonical languages** for ordinary submissions (with explicit non-`-O2` vs `-O2` compile flags, and all 6 C++ variants also enabled for SPJ):
     - `C++ 11` (no `-O2`, SPJ-capable), `C++ 11 With O2` (`-O2`, SPJ-capable)
     - `C++ 17` (no `-O2`, SPJ-capable), `C++ 17 With O2` (`-O2`, SPJ-capable)
     - `C++ 20` (no `-O2`, SPJ-capable), `C++ 20 With O2` (`-O2`, SPJ-capable)
     - `C 11` (no `-O2`), `C 11 With O2` (`-O2`)
     - `Python 3`, `Java 17`, `Rust`, `Go`
   - Do **NOT** add runtime legacy alias fallback hacks in `rhenium-judger`; emit an explicit `error_message` on unregistered languages instead of `None`.
   - Keep `0010_expand_language_catalog.sql` **strictly guarded and idempotent** per Owner decisions (`e940`, `e945`):
     - Enable the 12-language global catalog, including **Owner-explicitly-authorized restoration** (`e945`) of pre-existing `problem_language` / `contest_language` links on `C++ 17 With O2` (1,619 problems / 2,283 contests) and `C++ 20 With O2` (88 problems / 1 contest);
     - Run a pre-mutation effective-whitelist & contest×problem ID-intersection diff check that **aborts with exact diff report and zero writes** if any other disabled alias/row would expand effective permissions OR if any residual alias link lacks an already-present canonical link on that same entity (strictly forbidding any `INSERT` into `problem_language`/`contest_language`, permitting only pure duplicate alias deletion); update `judge_version`/`updated_at`/`cache_epoch`/`is_enabled` strictly on actual differences so re-running `0010` performs zero writes.
   - Update `db/legacy-migration/migrate_mysql_to_pg.py` (with canonical 12-language preflight) AND add standalone read-only-MySQL offline repair script `db/legacy-migration/repair_language_history.py` (reversible JSON rollback manifest, ambiguous/missing-source report, zero guesswork) to accurately convert/restore merged historical `C++`/`C++ With O2`/`C`/`C With O2` data from the MySQL source.
   - In the Classic frontend, display `C++ 11` as **`C++`**, `C++ 11 With O2` as **`C++ With O2`**, `C 11` as **`C`**, and `C 11 With O2` as **`C With O2`** across all 7 UI surfaces (keeping `ProblemEdit.vue <= 500` lines), and default the code editor to `C++` (`C++ 11`) when available.

## Out of Scope

- Adding any new database table (e.g., no `judge_dispatch_outbox` table).
- Modifying `judge.result` consumer `Progress` status comparison (`status <= $3`) or PostgreSQL progress update cadence.
- Adding runtime legacy language alias fallbacks inside `rhenium-judger`.
- Inserting new `problem_language` / `contest_language` links or silently expanding unauthorized whitelists inside `0010_expand_language_catalog.sql`.
- Fixing pre-existing unrelated Vitest (`App.test.ts`, 2 failures) or Playwright E2E baseline debt.

## Capabilities

### Modified Capabilities
- `judge-messaging`: Declare all 6 judge topology objects with `durable: false`, publish all judge messages with non-persistent `delivery_mode = 1`, and provide a scoped multi-channel pipelined batch publisher (`MqBatchPublisher`) with bounded channel init/close, shared deadline, `observed_at` timestamping, `task_id` attribution, and `NotSent` vs `Unconfirmed` distinction while preserving named topology, plain JSON, publisher confirms, and manual ack/DLQ semantics.
- `judge-result-and-rejudge`: Deduplicate rejudge metadata lookups, construct tasks chunk-by-chunk, and execute `tx.commit()`, cache invalidation, and bounded concurrent multi-channel Redis + RabbitMQ batch dispatch inside one managed task started before commit with zero new DB tables and exact per-item failure accounting; keep consumer `Progress` handling unchanged.
- `problem-tags-and-languages`: Expand the read-only seeded language catalog from 7 to 12 enabled languages with distinct non-`-O2` and `With O2` C/C++ entries for ordinary submissions and 6 SPJ-capable C++ entries.
- `judger-execution`: Load all 12 canonical language profiles with explicit non-`-O2` vs `-O2` compile args, exact canonical lookup without runtime alias fallback, and explicit `error_message` on unsupported languages.
- `submission-lifecycle`: Render `C++ 11` / `C++ 11 With O2` / `C 11` / `C 11 With O2` as `C++` / `C++ With O2` / `C` / `C With O2` across Classic UI views while preserving lossless historical language names and defaulting the submission editor to `C++` (`C++ 11`).

## Impact

- **Database & Migration**: `db/migrations/0010_expand_language_catalog.sql`, `db/seed/001_init_rbac_languages.sql`, `db/DB_init.sql`, `db/legacy-migration/migrate_mysql_to_pg.py`, `db/legacy-migration/repair_language_history.py`, `backend/apps/rhenium-api/tests/live_e2e.rs` (479 lines, +1/-0 migration registration).
- **Backend & Judger**: `config/languages.toml`, `backend/crates/rhenium-infra/src/mq/{mod.rs, batch.rs, tests.rs}`, `backend/crates/rhenium-submission/src/submit/{service.rs, task.rs}`, `backend/crates/rhenium-submission/src/rejudge/service.rs`, `backend/apps/rhenium-judger/src/{languages.rs, executor/dispatch.rs}`.
- **Frontend**: `frontend/src/features/submissions/languageDisplay.ts` wired into `ProblemSubmission.vue`, `StatusIndex.vue`, `StatusDetail.vue`, `ProblemEdit.vue` (kept `<= 500` lines), `ProblemJudgeSettings.vue`, `ContestForm.vue`, `DashboardTrends.vue`, plus Vitest tests.
- **OpenAPI / Contracts**: No wire schema changes (`LanguageDto` keeps `name`, `RejudgeResponse` keeps `{ total_count, failed_count }`).
