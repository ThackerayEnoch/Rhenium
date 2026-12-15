# Tasks: Implement `rhenium-monitor` Observability, Stuck-Submission Watchdog, and Audit Log Domain

## 1. Batch 1: Foundation Primitives, Migration, Infra Seams, and `rhenium-monitor` Vertical Slices

- [x] 1.1 Add migration, error code, and RBAC permission updates:
  - Create `db/migrations/0003_submission_intermediate_idx.sql` with partial index `idx_submission_intermediate_updated ON submission (updated_at ASC) WHERE status IN (5, 6, 7)`.
  - Add `ErrorCode::ErrorLogNotFound` (HTTP 404) in `backend/crates/rhenium-core/src/error.rs` and update unit tests.
  - Add `perm::MONITOR_MANAGE = "monitor:manage"` in `backend/crates/rhenium-auth/src/rbac.rs`, seed it for `sysadmin` and `admin` in `db/seed/001_init_rbac_languages.sql`, and update `backend/crates/rhenium-auth/src/rbac_tests.rs` (37 → 38 codes).
- [x] 1.2 Add observability seams in `rhenium-infra`:
  - Add lock-free `ApiMetrics` (`backend/crates/rhenium-infra/src/metrics.rs`, exported from `lib.rs`) with cumulative + rolling 5-minute counters, latency buckets, and unit tests.
  - Add `QueueMetrics` and `MqClient::inspect_queues` in `backend/crates/rhenium-infra/src/mq.rs` using a dedicated temporary channel per passive queue declare with timeout guard.
  - Add `CacheClient::get_submission_statuses` (single `MGET`) and `CacheClient::redis_info_sections` in `backend/crates/rhenium-infra/src/cache/client.rs`.
  - Add `StorageUsageStats` and zero-`unsafe`, symlink-skipping, bounded `StoragePaths::measure_usage` in `backend/crates/rhenium-infra/src/storage.rs` with unit tests.
- [x] 1.3 Implement `rhenium-monitor` vertical slices (`backend/crates/rhenium-monitor/`):
  - Update `Cargo.toml` to use existing `[workspace.dependencies]` (no new external crates; update only `rhenium-monitor`'s dependency edges in `backend/Cargo.lock`) and implement `MonitorRuntime` + `admin_routes<S>()` in `src/lib.rs`, removing `ping_monitor`.
  - Implement `src/system/{mod,dto,service}.rs` (`GET /api/admin/monitor/system`) with concurrent probes, partial degradation, Redis INFO parser, tolerant Judger parser, and unit tests.
  - Implement `src/overview/{mod,dto,service}.rs` (`GET /api/admin/monitor/overview`) with `tz_offset_mins` windowing, `summary`, `today_verdicts`, `today_languages`, 24h zero-filled `hourly_trend`, `active_contests`, and unit tests.
  - Implement `src/stuck/{mod,dto,service}.rs` (`GET /api/admin/monitor/stuck-submissions`) using `updated_at` staleness + Redis `JudgeStatusCache` freshness filter and unit tests.
  - Implement `src/errors/{mod,dto,service}.rs` (`GET /errors`, `GET /errors/{id}`, `PATCH /errors/{id}/resolve`, `POST /errors/resolve-batch`) with `monitor:manage` route/service guards, transactional `operation_log`, and validation tests.
  - Implement `src/operation_logs/{mod,dto,service}.rs` (`GET /api/admin/monitor/operation-logs`) with cursor pagination, multi-field filters, and `username` join.
  - Add `backend/crates/rhenium-monitor/tests/monitor_domain.rs` covering offline/validation/pure-logic and integration behavior.

## 2. Batch 2: `rhenium-api` Wiring, Contract Sync, and Full Repository Verification

- [x] 2.1 Wire `rhenium-monitor` and `ApiMetrics` into `rhenium-api`:
  - Attach `ApiMetrics` to `HttpGovernance` in `backend/apps/rhenium-api/src/http.rs` and verify metrics recording in `http_tests.rs`.
  - Store `ApiMetrics` and `MonitorRuntime` in `AppState` (`backend/apps/rhenium-api/src/main.rs`) with `FromRef` impls; mount `rhenium_monitor::admin_routes::<AppState>()` under `admin_monitor`.
  - Register all 8 monitor operations and DTO schemas in `backend/apps/rhenium-api/src/openapi.rs` and remove `ping_monitor` / `/api/admin/monitor/ping`.
  - Update `backend/apps/rhenium-api/src/router_tests.rs` to test `/api/admin/monitor/system`, `/overview`, `/stuck-submissions`, `/errors`, `/errors/{id}`, `/errors/{id}/resolve`, `/errors/resolve-batch`, and `/operation-logs` (including 401 anonymous, 403 lacking `monitor:view`, and 403 `monitor:view`-only denied on `monitor:manage` write endpoints before DB pool extraction).
- [x] 2.2 Synchronize generated contracts and run full quality gates:
  - Run `./scripts/sync-contracts.sh` to update `contracts/openapi.json`, `contracts/ts/ErrorCode.ts`, and `frontend/src/api/generated/schema.d.ts`.
  - Run `make fmt-check`, `make check` (workspace Clippy + Rust tests + `verify-contracts.sh` + frontend `vp check` / `vp test`), all-targets/all-features Clippy `-D warnings`, `make openspec-validate`, and `git diff --check`.
