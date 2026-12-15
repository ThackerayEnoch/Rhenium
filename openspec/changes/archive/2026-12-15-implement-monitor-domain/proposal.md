# Proposal: Implement `rhenium-monitor` Observability, Stuck-Submission Watchdog, and Audit Log Domain

## Why

The six core Rhenium API domains (`rhenium-auth`, `rhenium-user`, `rhenium-problem`, `rhenium-contest`, `rhenium-submission`, and runtime bootstrap/E2E) are complete, but `rhenium-monitor` still exposes only a placeholder `GET /api/admin/monitor/ping` handler. Meanwhile:

1. `system_error_log` is already populated asynchronously by `HttpGovernance` and `rhenium-submission`, and `operation_log` is already written across all administrative domains, yet neither table has any API query or resolution workflow.
2. Operators have no visibility into real-time PostgreSQL, Redis, RabbitMQ (`judge.task`/`judge.result` and both DLQs), local storage (`/data/rhenium`), `rhenium-judger` reachability, or API runtime request/error/latency metrics.
3. During contests or judger disruptions, submissions stuck in intermediate states (`Pending`, `Compiling`, `Judging`) cannot be surfaced centrally, nor can operators view today's verdict/language distributions, 24-hour submission trends, or active contest operational queues (`unread_clarifications`, in-contest pending submissions) in one dashboard view.

Replacing the monitor placeholder completes the final business crate inside `rhenium-api` before moving to Step 8 (`rhenium-judger` + `go-judge`).

## What Changes

1. **Permission & Error Code Extensions**:
   - Add `perm::MONITOR_MANAGE = "monitor:manage"` in `rhenium-auth` and `db/seed/001_init_rbac_languages.sql` (37 → 38 active permissions; granted to `sysadmin` and `admin`) to separate read-only monitoring (`monitor:view`) from `system_error_log` resolution writes (`monitor:manage`).
   - Add `ErrorCode::ErrorLogNotFound` (HTTP 404) in `rhenium-core`.
2. **Database Partial Index Migration**:
   - Add single-statement migration `db/migrations/0003_submission_intermediate_idx.sql` creating a partial index `idx_submission_intermediate_updated ON submission (updated_at ASC) WHERE status IN (5, 6, 7)` for sub-millisecond stuck-submission detection without write amplification on terminal rows.
3. **Infrastructure Observability Seams (`rhenium-infra`)**:
   - Add lock-free `ApiMetrics` (cumulative + rolling 5-minute request/status/timeout/latency-bucket counters).
   - Add `MqClient::inspect_queues` using a fresh short-lived channel per passive `queue_declare` (never risking the shared publish channel).
   - Add `CacheClient::get_submission_statuses` (single `MGET` batch) and `CacheClient::redis_info_sections` (`INFO server memory clients`, strictly zero `KEYS *`).
   - Add `StoragePaths::measure_usage` (safe, zero-`unsafe`, symlink-skipping, bounded directory walk for `judge/testcase/` and `upload/`).
4. **Monitor Domain Implementation (`rhenium-monitor`)** — replacing `/api/admin/monitor/ping` with 8 production endpoints under `/api/admin/monitor`:
   - `GET /api/admin/monitor/system` (`monitor:view`): concurrent, individually degrading health & metrics probe for PostgreSQL, Redis, RabbitMQ 4 queues, local storage (30s cache), configured `judgers` array (2s timeout, tolerant JSON decoding), and API process/request metrics (5s cache).
   - `GET /api/admin/monitor/overview` (`monitor:view`): unified dashboard overview with timezone-aware (`tz_offset_mins`) today/total counts, online users via `SessionStore`, `stuck_count`, `today_verdicts`, `today_languages`, 24-hour zero-filled `hourly_trend`, and `active_contests` operational summary (5s cache).
   - `GET /api/admin/monitor/stuck-submissions` (`monitor:view`): intermediate submissions exceeding `threshold_secs` based on `updated_at` (never `created_at`) cross-checked against Redis `JudgeStatusCache` to eliminate false positives on long-running active judges.
   - `GET /api/admin/monitor/errors` (`monitor:view`): cursor-paginated `system_error_log` list (omitting 32KB `detail`) with multi-field filters and `unresolved_count`.
   - `GET /api/admin/monitor/errors/{id}` (`monitor:view`): single error log detail with `detail` and `context`.
   - `PATCH /api/admin/monitor/errors/{id}/resolve` (`monitor:manage`): toggle `is_resolved` with transactional `operation_log` audit.
   - `POST /api/admin/monitor/errors/resolve-batch` (`monitor:manage`): batch resolve by explicit ID list (`1..=500`) or scoped filter predicates with transactional `operation_log` audit.
   - `GET /api/admin/monitor/operation-logs` (`monitor:view`): cursor-paginated `operation_log` list with multi-field filters and operator `username`.
5. **API Wiring & Contract Synchronization (`rhenium-api`)**:
   - Record request metrics in `HttpGovernance`, mount the 8 monitor routes in `admin_monitor` tier (removing `/api/admin/monitor/ping`), register OpenAPI paths/schemas, update route security tests, and synchronize `contracts/openapi.json`, `contracts/ts/ErrorCode.ts`, and `frontend/src/api/generated/schema.d.ts`.

## Impact

- **Affected Crates**: `rhenium-core`, `rhenium-auth`, `rhenium-infra`, `rhenium-monitor`, `rhenium-api`.
- **Affected DB / Seed**: `db/migrations/0003_submission_intermediate_idx.sql`, `db/seed/001_init_rbac_languages.sql`.
- **Affected Contracts**: 80 → 87 paths, 101 → 108 operations (`-1` `/api/admin/monitor/ping`, `+8` monitor routes), `+1` `ErrorCode::ErrorLogNotFound`.
- **Dependencies**: Zero new third-party crates; reuses existing `[workspace.dependencies]` (`moka`, `reqwest`, `sqlx`, `time`, `serde_json`, `tokio`, `tracing`).
