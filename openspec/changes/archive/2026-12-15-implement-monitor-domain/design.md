# Design: `rhenium-monitor` Observability, Stuck-Submission Watchdog, and Audit Log Domain

## 1. Context & Architectural Principles

Rhenium removed legacy `log_db_metrics`, `judge_server`, Nacos discovery, and VJudge remote queues (`docs/schema-and-requirements.md`), replacing them with:
- PostgreSQL 16 (34 tables, zero foreign keys, explicit `sqlx::Transaction` for multi-table writes),
- Redis (`SessionStore` ZSet `OnlineTokenIndex`, `JudgeStatusCache`, strictly zero `KEYS *`),
- RabbitMQ AMQP (`rhenium.judge.exchange`, `judge.task`, `judge.result`, `judge.dlx`, `judge.task.dlq`, `judge.result.dlq`),
- Local disk storage (`StoragePaths` rooted at `DATA_DIR`),
- Stateless `rhenium-judger` reachable over internal HTTP (`JUDGER_INTERNAL_URL`).

This design adheres strictly to workspace boundaries:
- `rhenium-monitor` depends only on `rhenium-core`, `rhenium-infra`, `rhenium-auth`, and existing workspace crates (zero dependency on `rhenium-user`/`rhenium-problem`/`rhenium-contest`/`rhenium-submission`).
- Zero new third-party dependencies or version bumps in `backend/Cargo.toml` or `backend/Cargo.lock` (`backend/Cargo.lock` may only update the internal `rhenium-monitor` package edge list for existing workspace crates).
- Zero `unsafe` code (`unsafe_code = "forbid"`), zero `.unwrap()`/`.expect()`/`panic!()` in production code, zero `std::sync::MutexGuard` across `.await`.
- Single-responsibility vertical slices inside `rhenium-monitor/src/` (keep each `.rs` source file concise, <= ~350 lines).

---

## 2. Decisions

### D1. Permission Split & Route-Level Security (`monitor:view` vs `monitor:manage`)
- `rhenium-auth::perm` adds `pub const MONITOR_MANAGE: &str = "monitor:manage";` (37 → 38 active permissions; `db/seed/001_init_rbac_languages.sql` inserts `monitor:manage` and binds it to `sysadmin` and `admin`).
- In `rhenium-api`, the `admin_monitor` tier remains mounted at `/api/admin/monitor` with `require_auth_middleware` + `require_permission_middleware(perm::MONITOR_VIEW)` and standard `http.max_body_bytes` body limit.
- Inside `rhenium-monitor::admin_routes()`, the two mutating endpoints (`PATCH /errors/{id}/resolve` and `POST /errors/resolve-batch`) wrap an inner route layer `require_permission_middleware(perm::MONITOR_MANAGE)` **and** call `PolicyGuard::require_permission(&actor, perm::MONITOR_MANAGE)?;` in their handlers. Thus, a caller holding only `monitor:view` is rejected with `403 PERM_FORBIDDEN` at the middleware layer **before** `PgPool` extraction or handler execution.
- Legacy placeholder `GET /api/admin/monitor/ping` and `ping_monitor` are removed completely.

### D2. Error Code & Partial Index Migration
- `rhenium-core::ErrorCode` adds `ErrorLogNotFound`, serialized as `"ERROR_LOG_NOT_FOUND"` and mapped to HTTP `404 Not Found`.
- `db/migrations/0003_submission_intermediate_idx.sql` adds:
  ```sql
  CREATE INDEX idx_submission_intermediate_updated
      ON submission (updated_at ASC)
      WHERE status IN (5, 6, 7);
  ```
  Because only active intermediate rows (`Pending = 5`, `Compiling = 6`, `Judging = 7`) enter this partial index, it stays tiny while making `stuck_count` and `/stuck-submissions` queries index-only/index-range scans.

### D3. Infrastructure Seams in `rhenium-infra`
1. **Lock-free `ApiMetrics` (`rhenium-infra/src/metrics.rs`)**:
   - Shared `Clone` handle wrapping `Arc<ApiMetricsInner>` storing `started_at: Instant`, cumulative atomic counters (`total_requests`, `status_2xx`, `status_4xx`, `status_5xx`, `timeouts`, `latency_lt_50ms`, `latency_lt_200ms`, `latency_lt_1000ms`, `latency_ge_1000ms`), and a 5-slot 60-second ring buffer (`[MinuteSlot; 5]`, each slot tagged by `AtomicU64` minute epoch `unix_secs / 60`) for rolling 5-minute counts (`requests_5m`, `errors_5xx_5m`, `timeouts_5m`).
   - `record(status_code: u16, elapsed: Duration, timed_out: bool)` uses only `Ordering::Relaxed` / `compare_exchange` on minute-epoch rollovers — zero mutexes, zero allocations, zero `.await`.
   - `HttpGovernance` in `rhenium-api/src/http.rs` records every request in `governance_middleware` right after receiving or timing out the response.
2. **AMQP Passive Queue Inspection (`MqClient::inspect_queues` in `rhenium-infra/src/mq.rs`)**:
   - Exposes `QueueMetrics { pub name: String, pub messages: u32, pub consumers: u32 }`.
   - Opens a **dedicated temporary channel** per queue (`self.connection.create_channel().await`) and runs `queue_declare(queue, QueueDeclareOptions { passive: true, ..Default::default() }, FieldTable::default())` under a bounded 3s timeout, then closes the temporary channel.
   - **Critical invariant**: MUST NEVER run passive declare on `self.publish_channel` because AMQP closes a channel on 404 NOT_FOUND.
   - Probes the 4 topology queues: `judge.task`, `judge.result`, `judge.task.dlq`, `judge.result.dlq`.
3. **Redis Inspection & Batch Status Read (`rhenium-infra/src/cache/client.rs`)**:
   - `CacheClient::get_submission_statuses(&self, ids: &[SubmissionId]) -> AppResult<HashMap<SubmissionId, JudgeStatusCache>>`: empty slice returns empty map; non-empty slice runs a single `MGET` across `RedisKey::SubmissionStatus(id)` keys and decodes valid payloads (logging & skipping corrupt entries, matching `get_submission_status`).
   - `CacheClient::redis_info_sections(&self, sections: &[&str]) -> AppResult<String>`: runs `INFO <section...>` under a bounded 3s timeout. Never uses `KEYS *`.
4. **Safe Bounded Storage Usage (`StoragePaths::measure_usage` in `rhenium-infra/src/storage.rs`)**:
   - `StorageUsageStats { pub testcases_bytes: u64, pub testcases_files: u64, pub uploads_bytes: u64, pub uploads_files: u64, pub truncated: bool }`.
   - Synchronous helper invoked exclusively via `tokio::task::spawn_blocking`. Walks `<root>/judge/testcase` and `<root>/upload` using `fs::symlink_metadata` (never follows symlinks, skips missing directories gracefully, caps recursion depth at 16 and total visited entries at `100_000`, setting `truncated = true` if cap reached). Zero `unsafe`.

### D4. `MonitorRuntime` Sub-State & Caching (`rhenium-monitor/src/lib.rs`)
- `MonitorRuntime` (`Clone`, extracted via `FromRef<S>`) encapsulates:
  - `judger_urls: Vec<String>` (initialized in `rhenium-api` as `vec![config.judger_internal_url.clone()]`; array shape preserves zero-breakage multi-node extensibility for Step 8),
  - `http: reqwest::Client` built with `connect_timeout(2s)`, `timeout(2s)`, `redirect(reqwest::redirect::Policy::none())` (prevents redirect-based SSRF),
  - Process-local `moka::future::Cache` instances (never stored in Redis):
    - `system_cache`: `Cache<(), SystemHealthDto>`, TTL `5s`, max capacity `1`,
    - `overview_cache`: `Cache<i16, MonitorOverviewDto>`, TTL `5s`, max capacity `64` (keyed by validated `tz_offset_mins`),
    - `storage_cache`: `Cache<(), StorageHealthDto>`, TTL `30s`, max capacity `1`.
- Note: In `rhenium-api::AppState`, `MonitorRuntime` is stored directly and exposed via `impl FromRef<AppState> for MonitorRuntime`.

### D5. Vertical Slices & Endpoint Specifications

#### Slice 1: `system/` — `GET /api/admin/monitor/system` (`monitor:view`)
- Runs 5 probes concurrently via `tokio::join!` (plus sync read of `ApiMetrics` & `PgPool` stats), cached 5s in `MonitorRuntime::system_cache`:
  1. **PostgreSQL (`postgres`)**:
     - Measures `SELECT 1` round-trip `latency_ms`.
     - Queries `pg_stat_activity` (`active_connections`, `idle_connections`, `total_connections`), `SHOW max_connections` (`max_connections`), `pg_database_size(current_database())` (`database_size_bytes`), and `pg_stat_database WHERE datname = current_database()` (`xact_commit`, `xact_rollback`, `cache_hit_ratio: Option<f64>` = `blks_hit / (blks_hit + blks_read)` when denominator > 0).
  2. **Redis (`redis`)**:
     - Measures `PING` round-trip `latency_ms`.
     - Parses `INFO server memory clients` via a pure, unit-tested parser (`redis_version`, `uptime_secs`, `connected_clients`, `used_memory_bytes`, `used_memory_human`, `maxmemory_bytes`).
  3. **RabbitMQ (`rabbitmq`)**:
     - Calls `mq.inspect_queues(&[JUDGE_TASK_QUEUE, JUDGE_RESULT_QUEUE, JUDGE_TASK_DLQ, JUDGE_RESULT_DLQ])`.
     - Returns `healthy`, per-queue `{ name, messages, consumers }`, plus convenience totals `dlq_messages_total`.
  4. **Storage (`storage`)**:
     - Served through 30s `storage_cache` calling `tokio::task::spawn_blocking(move || storage.measure_usage())`.
     - Returns `healthy`, `testcases_bytes`, `testcases_files`, `uploads_bytes`, `uploads_files`, `truncated` (never exposes raw host filesystem paths outside sanitized summary).
  5. **Judger Nodes (`judgers: Vec<JudgerNodeHealthDto>`)**:
     - Probes each configured URL concurrently (`<base>/health` and `<base>/metrics/system`, trimming trailing `/`).
     - Tolerant JSON deserialization (`serde_json::Value`): extracts `available_sandbox_permits` (`Option<u64>`) and optional future Step 8 fields (`max_concurrency`, `cpu_percent`, `memory_used_mb`, `uptime_secs`) if present, ignoring unknown fields.
     - Returns `{ name_or_host, reachable, latency_ms, available_sandbox_permits, extra_metrics, error }` (sanitized host/port label; never echoes credentials/query strings or raw internal stack traces).
  6. **API Process (`api`)**:
     - `uptime_secs`, `db_pool_size`, `db_pool_idle`, plus `ApiMetricsSnapshot` (`total_requests`, `status_2xx`, `status_4xx`, `status_5xx`, `timeouts`, `requests_5m`, `errors_5xx_5m`, `timeouts_5m`, `latency_buckets`).
- **Partial degradation guarantee**: If ANY individual probe fails (e.g., `rhenium-judger` offline before Step 8, or transient Redis/MQ timeout), ONLY that component reports `healthy: false` (or `reachable: false`) with a sanitized bounded error string, while `GET /api/admin/monitor/system` still returns HTTP `200`.

#### Slice 2: `overview/` — `GET /api/admin/monitor/overview?tz_offset_mins=0` (`monitor:view`)
- Validates `tz_offset_mins: Option<i16>` (default `0`, valid range `-720..=840`; out-of-range returns `400 VALIDATION_FAILED`).
- Cached 5s per `tz_offset_mins` in `MonitorRuntime::overview_cache`.
- Computes today's UTC window `[today_start_utc, tomorrow_start_utc)` purely in Rust (`time::OffsetDateTime::now_utc()` shifted by `UtcOffset::from_whole_seconds(offset_mins * 60)` to local midnight, converted back to UTC) — unit-tested across positive/negative offsets and midnight boundaries.
- Returns `MonitorOverviewDto`:
  - `summary`:
    - `total_users`, `online_users` (from `SessionStore::count_online_sessions()`, gracefully defaulting to `None` or `0`? No, fail cleanly or degrade — `SessionStore` errors degrade `online_users` only or fail via `AppError`? Consistent with monitor resilience: `online_users: u64` from `SessionStore::count_online_sessions()`, returning `0` with warn log only if Redis unavailable, or propagate? Let's keep DB queries required and degrade external MQ/Judger/Redis optional probes so overview never breaks when Judger is offline: `pending_queue_length: Option<u32>`, `online_judgers: u32`, `total_judgers: u32`, `online_users: u64` [0 if Redis unreachable with warn log]).
    - `total_problems`, `public_problems`, `active_contest_count`,
    - `today_submissions`, `today_accepted`, `total_submissions`, `total_accepted`,
    - `stuck_count` (count of intermediate submissions with `updated_at < NOW() - 300s`, cross-checked against Redis if <= 200 candidates so it stays consistent with `/stuck-submissions`),
    - `unresolved_error_count` (count of `system_error_log WHERE is_resolved = FALSE`).
  - `today_verdicts`: structured counts for all 13 `JudgeStatus` variants (`accepted`, `wrong_answer`, `time_limit_exceeded`, `memory_limit_exceeded`, `runtime_error`, `compile_error`, `presentation_error`, `system_error`, `submitted_failed`, `cancelled`, `pending`, `compiling`, `judging`).
  - `today_languages`: `Vec<LanguageSubmissionCountDto>` (`language_id`, `language_name`, `submission_count`, `accepted_count`), ordered by `submission_count DESC, language_id ASC`.
  - `hourly_trend`: exactly 24 entries (`Vec<HourlySubmissionTrendDto>`) covering `date_trunc('hour', NOW()) - interval '23 hours'` through current hour via PostgreSQL `generate_series`, each with `hour_start: OffsetDateTime`, `submissions: i64`, `accepted: i64`, `system_errors: i64` (`status IN (4, 10)`).
  - `active_contests` (E6): visible contests currently running (`is_visible = TRUE AND start_time <= NOW() AND end_time > NOW()`), ordered by `end_time ASC`, capped at 20, each returning `contest_id`, `title`, `end_time`, `remaining_secs`, `pending_submissions` (`status IN (5, 6, 7)`), `unread_clarifications` (`SUM(admin_unread_count)` from `contest_clarification_thread`). Aggregated without N+1 loops (single SQL with `LEFT JOIN` subqueries).

#### Slice 3: `stuck/` — `GET /api/admin/monitor/stuck-submissions` (`monitor:view`)
- Query params: `threshold_secs: Option<i64>` (default `300`, valid `30..=86_400`), `limit: Option<u32>` (default `50`, valid `1..=200`). Invalid params return `400 VALIDATION_FAILED`.
- Queries PostgreSQL:
  ```sql
  SELECT s.id, s.problem_id, p.display_id AS problem_display_id, s.user_id, u.username,
         s.contest_id, l.name AS language_name, s.status, s.judge_version,
         s.judger_node, s.created_at, s.updated_at
  FROM submission s
  LEFT JOIN problem p ON p.id = s.problem_id
  LEFT JOIN user_account u ON u.id = s.user_id
  LEFT JOIN language l ON l.id = s.language_id
  WHERE s.status IN (5, 6, 7)
    AND s.updated_at < NOW() - make_interval(secs => $1)
  ORDER BY s.updated_at ASC, s.id ASC
  LIMIT $2
  ```
- Fetches candidates up to `limit` (plus a small buffer or exact count), then runs a single `cache.get_submission_statuses(&candidate_ids)` (`MGET`).
- **Freshness filter (pure helper, unit-tested)**:
  - For each candidate, if Redis holds a `JudgeStatusCache` with `cached.submission_judge_version == row.judge_version` AND `now_unix - cached.updated_at < threshold_secs`, the submission is actively making progress on a judger and is **excluded** from the stuck list!
  - Otherwise it is kept with `stuck_secs = (now_unix - effective_last_update_unix).max(0)` (where `effective_last_update_unix` uses the fresher of `row.updated_at` and matching-version `cached.updated_at`).
  - If Redis `MGET` fails, log warning and fall back cleanly to DB `updated_at` without failing the endpoint.

#### Slice 4: `errors/` — System Error Logs & Resolution (`monitor:view` / `monitor:manage`)
- `GET /api/admin/monitor/errors` (`monitor:view`):
  - Cursor pagination (`cursor: Option<i64>`, `size: Option<u32>` default `20`, range `1..=100`, ordered by `id DESC`).
  - Optional filters:
    - `service`: validated in `["api", "judger"]` (else `400 VALIDATION_FAILED`),
    - `level`: validated in `["WARN", "ERROR", "FATAL"]` (else `400 VALIDATION_FAILED`),
    - `is_resolved: Option<bool>`,
    - `trace_id: Option<String>` (trimmed, non-empty, <= 64 chars, exact match),
    - `error_code: Option<String>` (trimmed, non-empty, <= 64 chars, exact match).
  - Returns `ErrorLogListDto { items, next_cursor, has_more, unresolved_count }` (omits `detail` column on list queries so large 32KB traces never bloat list payloads).
- `GET /api/admin/monitor/errors/{id}` (`monitor:view`):
  - Validates `id > 0` (else `400 VALIDATION_FAILED`).
  - Returns full `SystemErrorLogDetailDto` (including `detail` and `context`), or `404 ERROR_LOG_NOT_FOUND` when absent.
- `PATCH /api/admin/monitor/errors/{id}/resolve` (`monitor:manage`):
  - Body: `{ is_resolved: bool }`.
  - Runs inside `sqlx::Transaction`: `UPDATE system_error_log SET is_resolved = $1 WHERE id = $2 RETURNING ...` (returns `404 ERROR_LOG_NOT_FOUND` if no row), inserts `operation_log` (`op_type = "UPDATE"`, `target_type = "system_error_log"`, `target_id = Some(id)`, `summary = "更新系统异常排查状态"` / `"标记系统异常已处理"`), commits, returns updated `SystemErrorLogSummaryDto`.
- `POST /api/admin/monitor/errors/resolve-batch` (`monitor:manage`):
  - Body: `ResolveErrorLogBatchRequest`:
    - `is_resolved: Option<bool>` (default `true`),
    - `ids: Option<Vec<i64>>` (when present: must be non-empty, deduplicated count `1..=500`, every ID `> 0`),
    - `service: Option<String>` (`"api" | "judger"`),
    - `level: Option<String>` (`"WARN" | "ERROR" | "FATAL"`),
    - `error_code: Option<String>` (trimmed, 1..=64 chars),
    - `before: Option<OffsetDateTime>`.
  - **Mutual exclusivity & safety guard**:
    - Cannot combine `ids` with filter fields (`service`/`level`/`error_code`/`before`) — return `400 VALIDATION_FAILED`.
    - When `ids` is absent, at least one of `service`, `level`, `error_code`, or `before` MUST be provided — unscoped global batch update is rejected with `400 VALIDATION_FAILED`.
  - Runs inside `sqlx::Transaction`: updates only rows where `is_resolved IS DISTINCT FROM $target`, records a single `operation_log` (`op_type = "UPDATE"`, `target_type = "system_error_log"`, `target_id = None`, structured `detail` JSONB containing mode, filters/count, `is_resolved`, `affected_count`), commits, returns `{ affected_count: u64 }`.

#### Slice 5: `operation_logs/` — `GET /api/admin/monitor/operation-logs` (`monitor:view`)
- Cursor pagination (`cursor: Option<i64>`, `size: Option<u32>` default `20`, range `1..=100`, ordered by `id DESC`).
- Optional filters:
  - `user_id: Option<i64>` (`> 0`),
  - `op_type: Option<String>` (trimmed, 1..=50 chars, exact match),
  - `target_type: Option<String>` (trimmed, 1..=50 chars, exact match),
  - `target_id: Option<i64>`,
  - `is_success: Option<bool>`.
- Joins `LEFT JOIN user_account u ON u.id = ol.user_id` to include `username: Option<String>`.
- Returns `CursorPageData<OperationLogDto>` (`id`, `user_id`, `username`, `op_type`, `target_type`, `target_id`, `summary`, `detail`, `ip_address`, `is_success`, `created_at`).

---

## 3. Risks & Mitigations

1. **AMQP passive declare closing shared publish channel**: Mitigated by strictly opening and closing a dedicated temporary channel per queue inside `MqClient::inspect_queues`.
2. **Judger offline during Step 7 (before Step 8 implementation)**: Mitigated by concurrent 2s-timeout probing with per-node `reachable: false` degradation; `/system` and `/overview` still succeed with HTTP 200.
3. **False-positive stuck submissions on rejudges or long testcases**: Mitigated by basing staleness on `submission.updated_at` (never `created_at`) plus single-`MGET` Redis `JudgeStatusCache` cross-check against matching `submission_judge_version`.
4. **Blocking Tokio runtime on storage walk**: Mitigated by `tokio::task::spawn_blocking`, symlink skipping, bounded traversal cap (`100_000` entries / depth 16), and 30s `moka` cache.
5. **Sensitive data leakage in probe errors**: Mitigated by never echoing DSNs, passwords, raw host paths, or full upstream HTTP bodies in `/system` error messages.
