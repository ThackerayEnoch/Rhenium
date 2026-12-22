# Design: Harden Contest Rejudge MQ Dispatch & Expand Canonical Language Catalog

## Context

Owner decisions locked on Item 53 (`2ad8de53`, `74b2eecf`, `e940`, `91b57f6d`, `d1ba3ec2`, `d7473016`, `e945`):
1. Enable 12 distinct canonical languages for ordinary submissions (separating non-`-O2` and `With O2` variants: `C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`, plus `Python 3`, `Java 17`, `Rust`, `Go`; all 6 C++ variants also `is_spj = true`). Map legacy `C++ -> C++ 11` and `C -> C 11` via database/legacy migration scripts (no runtime alias fallback in judger). Keep `0010` guarded and idempotent: Owner explicitly authorizes (`e945`) activating pre-existing migrated bindings on `C++ 17 With O2` (1,619 problems / 2,283 contests) and `C++ 20 With O2` (88 problems / 1 contest), while aborting with an exact diff if any other unexpected disabled alias would silently expand effective whitelists and never inserting new whitelist links; provide a standalone read-only-MySQL offline repair script (`repair_language_history.py`, no guesswork on missing sources). Display `C++ 11`/`C++ 11 With O2`/`C 11`/`C 11 With O2` on Classic frontend as `C++`/`C++ With O2`/`C`/`C With O2` and default editor selection to `C++` (`C++ 11`).
2. Reject adding any new database table for rejudge dispatch; optimize RabbitMQ + Redis dispatch via multi-channel pipelined batch publishing and concurrent Redis indexing.
3. Fully disable RabbitMQ persistence (`durable: false` on all 6 exchange/queue declarations AND `delivery_mode = 1` on all published messages); leave `judge.result` consumer `Progress` status advancement (`status <= $3`) and all other consumer logic unchanged.

## Key Technical Decisions

### 1. Full MQ Queue Improvement Implementation (`backend/crates/rhenium-infra/src/mq/`)

#### 1.1 Module Split & Dependencies (`PLAN53-独审-05`)
- Split `backend/crates/rhenium-infra/src/mq.rs` (492 lines) into a directory module so every source file stays `<= 300` lines:
  - `mq/mod.rs`: `topology`, `MqConfig`, `MqClient`, `MqConsumer`, `declare_topology`, single-item `publish_json`, `inspect_queues`, shared helpers (`publish_properties`, `confirm_succeeded`, `encode_json`).
  - `mq/batch.rs`: `MqBatchPublisher`, `BatchPublishError`, `MqClient::open_batch_publisher`, `MqClient::publish_json_batch` convenience wrapper, per-chunk pipelining and `observed_at` + `task_id` confirm collector.
  - `mq/tests.rs`: unit tests for `durable: false` topology flags, `delivery_mode = 1` properties, confirm decisions, controlled-clock deadline attribution, and channel failure isolation.
- **Zero new dependencies**: uses existing `lapin = "4.12.3"`, `tokio` (`tokio::task::{Id, JoinSet}`, `tokio::sync::mpsc`, `tokio::time::{Instant, timeout, timeout_at}`), and `futures-lite` already in workspace `Cargo.toml` (`Cargo.toml` / `Cargo.lock` unchanged).

#### 1.2 Fully Non-Persistent Topology & Message Properties
- **`declare_topology`** (`mq/mod.rs`):
  - Exchanges `rhenium.judge.exchange` and `judge.dlx`: `ExchangeDeclareOptions { durable: false, ..Default::default() }`.
  - Queues `judge.task`, `judge.result`, `judge.task.dlq`, `judge.result.dlq`: `QueueDeclareOptions { durable: false, ..Default::default() }` (preserving `x-dead-letter-exchange` and `x-dead-letter-routing-key` args on `judge.task` and `judge.result`).
- **`publish_properties()`** (`mq/mod.rs`):
  - `BasicProperties::default().with_content_type("application/json".into()).with_delivery_mode(1)` (transient in-memory delivery; no type headers).

#### 1.3 Scoped Multi-Channel Batch Publisher (`MqBatchPublisher`, `PLAN53-独审-02`)
- **Connection & Channel Lifecycle (Fixes the 79-serial-open/close flaw)**:
  - `MqClient` keeps **1 shared TCP `Arc<Connection>`** and **1 resident `publish_channel`** strictly reserved for single-item `publish_json` (`POST /api/submissions` and `rhenium-judger` `judge.result`). Single-item publishes NEVER borrow batch channels, and batch publishing NEVER touches the resident `publish_channel`.
  - *Honest isolation boundary*: sharing one TCP `Connection` isolates AMQP channel state and avoids queuing single-item publishes behind bulk rejudge channel pipelines, while **not** claiming complete kernel TCP-buffer backpressure isolation.
  - **One batch publisher per rejudge operation (Channel-Owned Workers, Zero Deadlock)**: `MqClient::open_batch_publisher(&self, requested_channels: usize)` opens up to `BATCH_CHANNEL_CONCURRENCY = 4` (clamped to `1..=4` by `total_targets.div_ceil(DISPATCH_BATCH_SIZE)`) temporary `confirm_select` channels **once** at the start of a rejudge operation:
    - Each channel initialization (`create_channel()` + `confirm_select()`) runs concurrently in a `JoinSet` under an explicit per-channel timeout `CHANNEL_INIT_TIMEOUT = Duration::from_secs(5)`.
    - If 1..3 channels hang or error during init, failed slots are dropped and logged while the remaining healthy channels proceed without blocking.
    - If **all** channels fail init, `open_batch_publisher` returns `Err(AppError::internal(...))` so the caller fails all non-stale pending tasks deterministically as `BatchPublishError::NotSent` (`delivery_uncertain = false`).
  - **Dedicated per-channel worker model (`PLAN53-独审-02` exhaustion-safe)**:
    - Rather than an `mpsc` lease pool that could deadlock when the last healthy channel is dropped, `MqBatchPublisher::into_channels()` hands **each healthy `Channel` to its own dedicated worker task** (at most `4` workers). All workers pull the next 64-item chunk from a shared `Arc<tokio::sync::Mutex<VecDeque<Chunk>>>` queue.
    - If a channel suffers a fatal transport/protocol error mid-chunk, that worker marks unattempted items in its current chunk as `NotSent`, runs compensation for its chunk's failures, closes/drops its broken channel with a 500ms bound, and **exits cleanly**. Remaining healthy workers continue draining the shared queue.
    - Once all worker tasks exit (`while workers.join_next().await.is_some() {}`), the scheduler drains any remaining unpulled chunks from the shared queue directly (still skipping Redis `Ok(false)` stale versions without counting them as failures, and marking all non-stale remaining targets as `BatchPublishError::NotSent` with standard CAS `SubmittedFailed (10)` + `SystemErrorRecord` compensation).
    - Every healthy worker closes its own channel with a bounded `500ms` timeout (`channel.close(200, "batch publish complete".into())`) upon exhausting the queue, guaranteeing bounded cleanup with zero hanging waiters even if all 4 channels die mid-flight.
  - `MqClient::publish_json_batch` remains available as a convenience helper built on the same dedicated-channel worker runner.

#### 1.4 Exact Shared-Deadline Confirm Attribution (`observed_at` + `task_id -> local_idx`, `PLAN53-独审-02`)
- **Typed per-item failure classification (`BatchPublishError`)**:
  - `Encode(String)` — serialization failed before publish (`delivery_uncertain = false`).
  - `NotSent(String)` — deadline expired before `basic_publish` was invoked, or no healthy channel existed (`delivery_uncertain = false`).
  - `Rejected(String)` — RabbitMQ returned `Confirmation::Nack`, mandatory-returned `Confirmation::Ack(Some(_))`, or `Confirmation::NotRequested` (`delivery_uncertain = false`).
  - `Unconfirmed(String)` — `basic_publish` was attempted or sent, but broker confirmation did not arrive at or before `deadline`, or transport/task errored after send (`delivery_uncertain = true`).
- **Chunk execution algorithm (up to `64` items per chunk, one shared absolute `deadline = Instant::now() + PUBLISH_TIMEOUT`)**:
  1. Allocate `results: Vec<Option<Result<(), BatchPublishError>>> = vec![None; items.len()]`.
  2. Encode all items via `encode_json`. Encoding failures write `results[i] = Some(Err(BatchPublishError::Encode(...)))` immediately without aborting subsequent items.
  3. Maintain `confirm_set: JoinSet<(usize, Result<Confirmation, lapin::Error>, Instant)>` and `task_indices: HashMap<tokio::task::Id, usize>` mapping every spawned confirm task's `Id` to its `local_idx`.
  4. **Publish phase** (for each encoded `(local_idx, body)`):
     - Check `if Instant::now() >= deadline`: **stop starting further publishes**; mark this item and all subsequent encoded items as `results[j] = Some(Err(BatchPublishError::NotSent("chunk deadline exceeded before publish")))` (`delivery_uncertain = false`) and break.
     - Execute `tokio::time::timeout_at(deadline, channel.basic_publish(JUDGE_EXCHANGE.into(), routing_key.into(), BasicPublishOptions { mandatory: true, ..Default::default() }, &body, publish_properties())).await`:
       - `Ok(Ok(confirm))`: spawn `async move { let res = confirm.await; let observed_at = Instant::now(); (local_idx, res, observed_at) }` onto `confirm_set` and insert `(handle.id(), local_idx)` into `task_indices`.
       - `Ok(Err(err))`: record `results[local_idx] = Some(Err(BatchPublishError::Unconfirmed(err.to_string())))`, mark channel unhealthy, and break publish loop (marking remaining unattempted encoded items as `NotSent`).
       - `Err(_elapsed)`: record `results[local_idx] = Some(Err(BatchPublishError::Unconfirmed("publish frame timed out at deadline")))` (`delivery_uncertain = true`), mark subsequent unattempted encoded items as `NotSent` (`delivery_uncertain = false`), and break publish loop.
  5. **Confirm reap phase** (decoupled from reaper scheduling latency via `observed_at`):
     - Helper `record_joined(joined, &mut results, &mut task_indices, deadline)`:
       - `Ok((local_idx, Ok(confirmation), observed_at))`: remove `local_idx`'s task entry; if `observed_at <= deadline`, map `confirmation` (`Ack(None) -> Ok(())`, `Ack(Some(_)) / Nack / NotRequested -> Err(Rejected)`); if `observed_at > deadline`, record `Err(Unconfirmed("confirmation arrived after deadline"))` (late Ack NEVER counts as success).
       - `Ok((local_idx, Err(err), _))`: record `Err(Unconfirmed(err.to_string()))`.
       - `Err(join_err)`: look up `let local_idx = task_indices.remove(&join_err.id())` and record `Err(Unconfirmed(format!("confirm task failed: {join_err}")))` at that exact `local_idx`!
     - Loop `tokio::time::timeout_at(deadline, confirm_set.join_next_with_id()).await` until `Ok(None)` or `Err(_elapsed)`.
     - Immediately upon `Err(_elapsed)`, run a non-blocking drain `while let Some(joined) = confirm_set.try_join_next_with_id()` calling `record_joined(...)` — **every confirm task that resolved with `observed_at <= deadline` before reaping is preserved**!
     - Call `confirm_set.abort_all()`, drain any remaining aborted tasks via `join_next_with_id()`, and fill any remaining `None` slots (guaranteed to be sent-but-unconfirmed) with `Err(BatchPublishError::Unconfirmed("confirm deadline exceeded (delivery uncertain)"))`.
  - Testability seam: factor the chunk confirm collector behind a small internal trait/function parameterized by a clock (`Instant::now`) and confirm future stream so controlled-clock unit tests deterministically exercise on-time Ack, late Ack, delayed reaping, publish block at deadline, and task panic without flakiness.

### 2. Rejudge Managed Transaction-to-Dispatch Task & Exact Compensation (`rhenium-submission`, `PLAN53-独审-01` & `02`)

- **Zero new DB tables**; `rhenium-submission/src/consumer/{mod.rs, handler.rs}` remain completely untouched.
- **Deduplicated Metadata & On-Demand Chunked Task Construction**:
  - Deduplicate `(problem_id, contest_id, language_id)` tuples via `BTreeSet`, call `TaskMetadata::load` once per unique tuple, and build `metadata_map: HashMap<(ProblemId, Option<ContestId>, i64), TaskMetadata>`.
  - Keep `cases: BTreeMap<ProblemId, Vec<InternalJudgeCaseSpec>>` and `targets: Vec<Target>` (`id`, `problem_id`, `contest_id`, `language_id`, `code`, `judge_version`) in `Arc`s; build `InternalJudgeTask` **per 64-item chunk** inside each concurrent worker so at most `4 × 64 = 256` tasks exist in memory simultaneously (never pre-cloning 5,000 full payloads).
- **Managed Task Covering `tx.commit()` + `invalidate_statistics()` + Multi-Channel `dispatch_batch()` (`PLAN53-独审-01`)**:
  - In `rejudge/service.rs`, **before calling `tx.commit().await`**, move the validated `Transaction<'static, Postgres>`, `targets`, `metadata_map`, `cases`, `users`, `contests`, `total_count`, `trace_id`, and cloned `PgPool` / `CacheClient` / `MqClient` / `SystemErrorLogger` handles into ONE `tokio::spawn` managed task:
    1. `tx.commit().await.map_err(AppError::internal)?` — rollback on failure yields zero invalidations and zero publishes.
    2. `invalidate_statistics(&cache, users, contests).await`.
    3. `let failed_count = dispatch_batch(&pool, &cache, &mq, &errors, targets, metadata_map, cases, &trace_id).await;`
    4. Return `Ok(RejudgeResponse { total_count, failed_count })`.
  - HTTP handler awaits the `JoinHandle`; client disconnect or 30s timeout detaches the handle so commit receipt wait, invalidation, and all remaining chunks finish cleanly.
  - **Explicit Recovery Boundary**: Covers in-process HTTP disconnect/timeout only; abrupt process crash (`SIGKILL`) or ambiguous PG network disconnect mid-`COMMIT` recovers via `GET /api/admin/monitor/stuck-submissions` and manual admin rejudge.
- **Bounded 4-Worker Channel-Owned Chunk Pipeline & Exact Compensation (`dispatch_batch`)**:
  - Open ONE `MqBatchPublisher` for the entire rejudge (`requested = targets.len().div_ceil(64).clamp(1, 4)`). Partition `targets` into `64`-item chunks placed in a shared `Arc<tokio::sync::Mutex<VecDeque<Vec<Target>>>>`.
  - Spawn **one dedicated worker task per healthy channel** (`<= 4` workers in a `JoinSet`, constructing at most `4 × 64 = 256` `InternalJudgeTask` structs on demand). Each worker pulls the next chunk, runs concurrent Redis `index_pending_submission` via `JoinSet`, skips `Ok(false)` stale versions without incrementing `failed_count`, builds `ready_tasks` for `Ok(true)` items, publishes on its own dedicated `Channel` via `publish_chunk`, compensates failures, and exits cleanly (closing its channel within `500ms`) if its channel suffers a fatal error or the queue is empty.
  - After all worker tasks exit, if the shared queue is still non-empty (all channels died mid-flight or failed init), the scheduler drains every remaining chunk: runs Redis `index_pending_submission` (still skipping `Ok(false)` stale versions so they are NOT counted as failures) and routes all non-stale items to failure compensation as `BatchPublishError::NotSent` (`delivery_uncertain = false`).
  - Failure compensation per failed Redis/MQ item:
    - Increment `failed_count` and emit `SystemErrorRecord(ErrorService::Api, "Failed to dispatch judge task")` with `{ submit_id, judge_version, stage, delivery_uncertain, error_kind }`.
    - Run CAS `UPDATE submission SET status = 10 WHERE id = $1 AND judge_version = $2 AND status = 5`:
      - `rows_affected() == 1`: call `cache.finish_pending_submission(&failed_status)` (warn on Redis error).
      - `rows_affected() == 0`: row already moved to `6`/`7`/terminal (e.g., delivered despite confirm timeout) or superseded by a newer `judge_version` — do NOT overwrite DB or newer cache entry; emit warning noting CAS miss while keeping `failed_count` & `SystemErrorRecord`.
      - `Err(db_err)`: log `tracing::error!` + secondary `SystemErrorRecord`, without aborting remaining items.
  - **Measurable Performance Targets**: Verify end-to-end timing against isolated **3,270** and **5,000** submission fixtures with duplicated large `spj_code` and 50–100 testcases per problem; record actual elapsed time and verify zero undispatched orphans (distinguishing normally queued `Pending` awaiting judger from undispatched orphans).

### 3. Canonical 12-Language Catalog (`config/languages.toml` & `rhenium-judger`)

All 12 languages are enabled for ordinary submissions (`GET /api/languages`, `problem_language`, `contest_language`); all 6 C++ profiles also have `is_spj = true`:

| `sort_order` | Canonical `name` | Frontend Label | `is_spj` | Compile Command (`config/languages.toml`) | ACM Compensation |
| --- | --- | --- | --- | --- | --- |
| 5 | `C++ 11` | `C++` | `true` | `["/usr/bin/g++", "-DONLINE_JUDGE", "-std=c++11", "main.cpp", "-o", "main"]` | 1x time, 1x mem |
| 8 | `C++ 11 With O2` | `C++ With O2` | `true` | `["/usr/bin/g++", "-DONLINE_JUDGE", "-O2", "-std=c++11", "main.cpp", "-o", "main"]` | 1x time, 1x mem |
| 10 | `C++ 17` | `C++ 17` | `true` | `["/usr/bin/g++", "-DONLINE_JUDGE", "-std=c++17", "main.cpp", "-o", "main"]` | 1x time, 1x mem |
| 12 | `C++ 17 With O2` | `C++ 17 With O2` | `true` | `["/usr/bin/g++", "-DONLINE_JUDGE", "-O2", "-std=c++17", "main.cpp", "-o", "main"]` | 1x time, 1x mem |
| 15 | `C++ 20` | `C++ 20` | `true` | `["/usr/bin/g++", "-DONLINE_JUDGE", "-std=c++20", "main.cpp", "-o", "main"]` | 1x time, 1x mem |
| 17 | `C++ 20 With O2` | `C++ 20 With O2` | `true` | `["/usr/bin/g++", "-DONLINE_JUDGE", "-O2", "-std=c++20", "main.cpp", "-o", "main"]` | 1x time, 1x mem |
| 20 | `C 11` | `C` | `false` | `["/usr/bin/gcc", "-DONLINE_JUDGE", "-std=c11", "main.c", "-o", "main", "-lm"]` | 1x time, 1x mem |
| 22 | `C 11 With O2` | `C With O2` | `false` | `["/usr/bin/gcc", "-DONLINE_JUDGE", "-O2", "-std=c11", "main.c", "-o", "main", "-lm"]` | 1x time, 1x mem |
| 30 | `Python 3` | `Python 3` | `false` | *(interpreted)* | 3x time, +64 MiB |
| 40 | `Java 17` | `Java 17` | `false` | `["/bin/sh", "-c", "javac -encoding UTF-8 Main.java && jar -J-Djava.io.tmpdir=. cf Main.jar *.class"]` | 2x time, 2x+64 MiB |
| 50 | `Rust` | `Rust` | `false` | `["/usr/bin/rustc", "-O", "--edition", "2021", "main.rs", "-o", "main"]` | 1x time, 1x mem |
| 60 | `Go` | `Go` | `false` | `["/usr/bin/go", "build", "-p=1", "-o", "main", "main.go"]` | 1x time, +64 MiB |

- **Compile-semantic change note (`PLAN53-独审-03`)**: Splitting explicit `With O2` variants means rejudging submissions stored under non-`With O2` `C++ 17`/`C++ 20`/`C 11` compiles without `-O2` (matching legacy OJ semantics).
- **No runtime alias fallback**: `LanguagesRegistry::get(name)` performs exact canonical lookup against `REQUIRED: [&str; 12]`.
- **Actionable diagnostic**: When `self.languages.get(&task.language_name)` returns `None`, `executor/dispatch.rs` emits `JudgeStatus::SystemError` with `Some(format!("unsupported language: {}", task.language_name))` instead of `None`.

### 4. Guarded Idempotent Migration (`0010`) & Historical MySQL Scripts (`PLAN53-独审-03` & `04`, Owner `e940` & `e945`)

#### 4.1 Unified Canonical Alias Table (Identical in SQL `0010`, `migrate_mysql_to_pg.py`, and `repair_language_history.py`)
Normalized key = `lower(regexp_replace(btrim(raw), '\s+', ' ', 'g'))`:
- `"c++"`, `"cpp"`, `"g++"`, `"c++11"`, `"c++ 11"` -> `"C++ 11"`
- `"c++ with o2"`, `"c++11 with o2"`, `"c++ 11 with o2"`, `"c++witho2"`, `"c++11witho2"` -> `"C++ 11 With O2"`
- `"c++14"`, `"c++ 14"`, `"c++17"`, `"c++ 17"` -> `"C++ 17"`
- `"c++17 with o2"`, `"c++ 17 with o2"`, `"c++17witho2"` -> `"C++ 17 With O2"`
- `"c++20"`, `"c++ 20"` -> `"C++ 20"`
- `"c++20 with o2"`, `"c++ 20 with o2"`, `"c++20witho2"` -> `"C++ 20 With O2"`
- `"c"`, `"c11"`, `"c 11"`, `"gcc"` -> `"C 11"`
- `"c with o2"`, `"c11 with o2"`, `"c 11 with o2"`, `"cwitho2"`, `"c11witho2"` -> `"C 11 With O2"`
- `"python"`, `"python3"`, `"python 3"` -> `"Python 3"`
- `"java"`, `"java17"`, `"java 17"` -> `"Java 17"`
- `"rust"` -> `"Rust"`
- `"go"`, `"golang"` -> `"Go"`

#### 4.2 `db/migrations/0010_expand_language_catalog.sql` (Guarded Against Silent Expansion, Zero New Links & Strictly Idempotent)
1. **Pre-mutation effective-whitelist & actual-ID intersection guard (`DO $$ ... $$`, `PLAN53-独审-04`, Owner `e945`)**:
   - Compute pre-migration vs post-migration effective enabled language sets at three levels:
     a. Per problem (`problem_language JOIN language WHERE is_enabled`),
     b. Per contest (`contest_language JOIN language WHERE is_enabled`), AND
     c. Per `(contest_id, problem_id)` pair using **actual `language_id` intersection** (`contest_problem JOIN problem_language pl ON pl.problem_id = cp.problem_id JOIN contest_language cl ON cl.contest_id = cp.contest_id AND cl.language_id = pl.language_id JOIN language l ON l.id = pl.language_id AND l.is_enabled`).
   - Owner (`e945`) **explicitly authorizes** restoring pre-existing bindings on ONLY the two canonical `With O2` rows (`name IN ('C++ 17 With O2', 'C++ 20 With O2')` where `is_enabled = FALSE` before `0010`: 1,619 problems / 2,283 contests and 88 problems / 1 contest in the live DB).
   - **Strict zero-new-link rule for residual aliases**: If ANY `problem_language` or `contest_language` row references a non-canonical residual alias (`alias_id != canonical_id`) AND that same `(problem_id)` or `(contest_id)` does **NOT** already have `(owner_id, canonical_id)` (including the mismatched-ID case where a problem binds an enabled alias `A` while a contest binds canonical `C`), OR if ANY unauthorized problem, contest, or `(contest_id, problem_id)` pair would gain a newly submittable language after `0010`, **`0010` MUST `RAISE EXCEPTION` listing the exact diff (`scope, entity_id, language_id, language_name, target_canonical_name`) and abort the transaction with ZERO writes**, never inserting new link keys or silently expanding permissions!
2. **Upsert & enable 12 canonical languages (diff-guarded)**: `INSERT INTO language (...) ON CONFLICT (name) DO UPDATE ... WHERE (language.description, language.compile_command, language.starter_code, language.is_spj, language.is_enabled, language.sort_order) IS DISTINCT FROM (EXCLUDED.description, EXCLUDED.compile_command, EXCLUDED.starter_code, EXCLUDED.is_spj, EXCLUDED.is_enabled, EXCLUDED.sort_order)` — preserves existing row IDs and writes zero rows when already up to date.
3. **Single-pass residual alias cleanup (zero `INSERT`s into `problem_language`/`contest_language`, diff-guarded)**:
   - Snapshot any non-canonical `language` rows whose normalized name maps to one of the 12 canonical names (`alias_id != canonical_id`).
   - Repoint `submission.language_id` from `alias_id` -> `canonical_id` (`WHERE language_id = alias_id`).
   - Because step 1 already aborted if any alias link lacked an existing canonical link on the same entity, `problem_language` and `contest_language` cleanup performs **ONLY pure duplicate deletion** (`DELETE FROM problem_language WHERE language_id = alias_id` / `DELETE FROM contest_language WHERE language_id = alias_id` — zero `INSERT`s!), recording affected entity IDs only when rows were actually deleted.
   - Disable old alias `language` rows **only with `WHERE id = alias_id AND is_enabled = TRUE`** so already-disabled aliases incur **zero** updates and do NOT trigger `trg_language_updated_at` on re-run!
4. **Normalize `problem.spj_language` (diff-guarded)**: Update `problem` rows whose `spj_language` normalizes to one of the 6 canonical C++ SPJ names AND `spj_language IS DISTINCT FROM canonical_spj`, incrementing `judge_version = judge_version + 1` and recording affected `problem_id`s only for changed rows.
5. **Zero new whitelist insertions**: `0010` NEVER executes `INSERT` into `problem_language` or `contest_language`.
6. **Conditional `cache_epoch` bumps**: Bump `('languages_global', 0)` only if `language` had `> 0` inserted/updated rows; bump `('problem_detail', pid)` and `('contest_detail', cid)` only for actually modified entities (including entities whose effective language set changed via authorized `C++ 17/20 With O2` restoration on run 1). A second run of `0010` performs **zero** row updates, **zero** timestamp updates, **zero** `judge_version` increments, and **zero** `cache_epoch` bumps.
7. **Sync fresh-init files**: Update `db/seed/001_init_rbac_languages.sql` and `db/DB_init.sql` (including `schema_migrations` version 10) to match all 12 canonical languages.

#### 4.3 `db/legacy-migration/migrate_mysql_to_pg.py` & `db/legacy-migration/repair_language_history.py` (`PLAN53-独审-03` & `05`)
- **`migrate_mysql_to_pg.py`**: Update `DEFAULT_LANG_NAME_ALIASES` and `DEFAULT_SPJ_LANG_ALIASES` to the unified 12-language alias table and add a mandatory **12-language preflight check** (fail fast if any canonical language is missing or disabled in PG; never silently insert a disabled alias or fall back to an arbitrary first language).
- **Standalone offline repair tool `db/legacy-migration/repair_language_history.py`**: Connects read-only to legacy MySQL and read-write to target PG; preflights 12 canonical languages; matches PG records against MySQL by stable ID + verification fields (`submission`: `id`, `problem_id`, `user_id`/`username`, `code` SHA-256; `problem`: `id`, `problem_id`/`title`; `contest`: `id`, `title`); supports `--dry-run`, `--apply --manifest-out <path>` (reversible JSON rollback manifest), and `--rollback <manifest>`; emits a separate missing-source/ambiguous report and strictly forbids guessing on unmatched/ambiguous rows.

### 5. Classic Frontend Language Display & Default Selection

- Shared helper `frontend/src/features/submissions/languageDisplay.ts`: `'C++ 11' -> 'C++'`, `'C++ 11 With O2' -> 'C++ With O2'`, `'C 11' -> 'C'`, `'C 11 With O2' -> 'C With O2'`, all other strings unchanged.
- Wire across all 7 Classic surfaces (`ProblemSubmission.vue` with default `C++ 11` -> `C++ 17` -> first available, `StatusIndex.vue`, `StatusDetail.vue`, `ProblemEdit.vue` kept strictly `<= 500` lines, `ProblemJudgeSettings.vue` keeping canonical `option-value="name"`, `ContestForm.vue`, `DashboardTrends.vue`).

## Deployment, Cutover & Matched Rollback Plan (`PLAN53-独审-06`)

Because RabbitMQ rejects declaring a `durable: false` object over an existing `durable: true` object (and vice versa) with AMQP `406 PRECONDITION_FAILED`, both sides MUST switch topology atomically during a short maintenance cutover:

1. **Step 1 — Dual-entry ingress freeze & drain**:
   - Close ordinary submissions (`site.features.allow_submission = false`) AND freeze admin rejudge operations (maintenance window / no active rejudge requests).
   - Wait until all in-flight managed rejudge background tasks complete AND `judge.task` + `judge.result` queues drain to `messages_ready = 0, messages_unacknowledged = 0`.
2. **Step 2 — Inspect & preserve DLQs (never delete blindly)**:
   - Inspect `judge.task.dlq` and `judge.result.dlq`. If either queue has `messages > 0`, export/archive every message to a timestamped backup file with an exact message-count receipt before continuing.
3. **Step 3 — Pre-stage & offline-validate**:
   - Stage the new 12-language `durable: false` `rhenium-judger`, `rhenium-api`, and Classic frontend artifacts and offline-validate any mounted `RHENIUM_LANGUAGES_CONFIG` (all 12 profiles valid) **without starting any new node against the old broker yet**.
4. **Step 4 — Stop BOTH services, then targeted delete of ONLY the 6 judge objects**:
   - Stop ALL `rhenium-api` and `rhenium-judger` instances completely.
   - Delete **ONLY** the 6 named judge objects (`rhenium.judge.exchange`, `judge.dlx`, `judge.task`, `judge.result`, `judge.task.dlq`, `judge.result.dlq`) via RabbitMQ CLI/HTTP API. **Strictly forbid** wiping the RabbitMQ data volume or resetting the vhost!
5. **Step 5 — Database migration & optional historical repair**:
   - Apply `0010_expand_language_catalog.sql` (verifying zero unexpected-expansion abort).
   - If restoring previously merged MySQL language splits, run `repair_language_history.py --dry-run`, review any missing/ambiguous report with Owner, then `--apply --manifest-out <path>`.
6. **Step 6 — Start upgraded pair & verify before re-opening ingress**:
   - Start ALL upgraded `rhenium-judger` nodes, then upgraded `rhenium-api` and frontend.
   - Verify BOTH `rhenium-judger` and `rhenium-api` connect cleanly with **zero AMQP 406**, `/health` is green, and `GET /api/languages` returns all 12 enabled languages; only then re-enable `allow_submission = true`.
7. **Matched Rollback & Recovery (NEVER mix `durable: true` and `durable: false` peers; NEVER open 7-language judgers while `0010` stays applied)**:
   - Prefer rolling forward if a minor bug occurs; if rollback to `durable: true` is required while `0010` remains applied:
     1. Repeat dual-entry freeze + drain in-flight batches/`judge.task`/`judge.result` + inspect & archive non-empty DLQs with count receipt.
     2. Stop BOTH `rhenium-api` and `rhenium-judger`, then delete ONLY the 6 `durable: false` judge objects.
     3. Start a **mandatory matched 12-language `durable: true` pair** (`rhenium-api` + 12-language `durable: true` `rhenium-judger`). If no matched 12-language `durable: true` package is staged, **do NOT fall back to old 7-language judgers — roll forward instead**! (Note: `repair_language_history.py --rollback <manifest>` only reverts the offline MySQL history repair; it does NOT revert `0010` and MUST NEVER be treated as a substitute for a 12-language judger or as permission to open old 7-language judgers to traffic.)
     4. Verify both sides healthy with zero 406 and capable of executing all 12 canonical languages before re-opening ingress.
   - For transient message loss after an abrupt RabbitMQ/process crash: inspect `GET /api/admin/monitor/stuck-submissions` and manually rejudge affected submissions/contests.
