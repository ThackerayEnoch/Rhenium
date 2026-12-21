# monitor-observability Specification

## Purpose

Define Rhenium's administrative infrastructure health probing, unified dashboard overview metrics, and stuck-submission watchdog under `/api/admin/monitor`.

## Requirements

### Requirement: System health endpoint probes infrastructure concurrently with per-component degradation
`GET /api/admin/monitor/system` MUST require `monitor:view`, cache for 5s, and concurrently probe PostgreSQL, Redis (no `KEYS *`), RabbitMQ queues (dedicated passive channel), local storage (30s cache, zero `unsafe`, skipping symlinks), `judgers` (2s timeout, tolerant parser unwrapping `ApiResponse` `data` or flat objects), and lock-free API metrics, degrading individual failures cleanly with HTTP 200.

#### Scenario: Judger node is unreachable while database, cache, and queue are healthy
- **WHEN** an admin holding `monitor:view` calls `GET /api/admin/monitor/system` while `rhenium-judger` is stopped
- **THEN** the response returns HTTP 200 with `postgres.healthy = true`, `redis.healthy = true`, `rabbitmq.healthy = true`, and the configured judger entry marked `reachable = false` with a sanitized error summary

#### Scenario: Judger metrics wrapped in ApiResponse data envelope are parsed into health output
- **WHEN** `rhenium-judger` responds to `GET /metrics/system` with `{"code":0,"message":"ok","data":{"available_sandbox_permits":6,"max_concurrency":8,"active_tasks":2,"uptime_secs":120,"memory_used_mb":42.5,"go_judge_reachable":true}}`
- **THEN** `GET /api/admin/monitor/system` extracts `available_sandbox_permits = 6` and surfaces `max_concurrency`, `active_tasks`, `uptime_secs`, `memory_used_mb`, and `go_judge_reachable` under `extra_metrics`

#### Scenario: Passive RabbitMQ queue probe isolates channel failures
- **WHEN** `MqClient::inspect_queues` inspects topology queues
- **THEN** it uses a dedicated temporary AMQP channel per queue rather than the shared publish channel so a missing queue error cannot disrupt task publication

### Requirement: Monitor overview endpoint aggregates timezone-aware dashboard metrics, verdicts, trends, and active contests

`GET /api/admin/monitor/overview` MUST require `monitor:view`, validate `tz_offset_mins` (`-720..=840`, default `0`), and bound shared and local overview cache age to 5 seconds (at most 3 and 2 seconds respectively, both clamped to midnight). It MUST return summary counts, all 13 local-day verdicts, local-day languages, 24 rolling hourly buckets and active contests. Judger probes run independently of the aggregate cache.

#### Scenario: Overview respects timezone offset and zero-fills 24 hourly buckets
- **WHEN** an admin calls `GET /api/admin/monitor/overview?tz_offset_mins=480`
- **THEN** today's submission, accepted, verdict, and language totals align to UTC+8 midnight via the shared locked aggregate without crossing midnight into stale previous-day data
- **AND** `hourly_trend` returns the current hour and previous 23 hours as ordered timestamped buckets, with zeros for hours without submissions, even when the series crosses local midnight
- **AND** `summary` includes users, online sessions, problems, contests, today and total submissions, `stuck_count`, Judger and queue counts, and unresolved errors
- **AND** the response exposes all 13 `JudgeStatus` values as `today_verdicts`, languages as `today_languages`, hourly buckets as `hourly_trend`, and contests as `active_contests`
- **AND** the locked shared cache is keyed by timezone offset and day

#### Scenario: Out-of-range timezone offset is rejected
- **WHEN** an admin calls `GET /api/admin/monitor/overview?tz_offset_mins=900`
- **THEN** the endpoint returns HTTP 400 with `ErrorCode::ValidationFailed`

#### Scenario: Queue sampling is unavailable
- **WHEN** other overview sources succeed and task-queue sampling fails
- **THEN** the response reports a null pending queue length and preserves the other available values

### Requirement: Stuck-submission watchdog detects stale intermediate submissions using updated_at and Redis progress cross-checking
`GET /api/admin/monitor/stuck-submissions` MUST require `monitor:view`, validate `threshold_secs` (`30..=86400`, default `300`) and `limit` (`1..=200`, default `50`), and query intermediate submissions (`status IN (5, 6, 7)`) whose `updated_at` exceeds `threshold_secs` oldest-first. It MUST NOT use `created_at`, and MUST cross-check candidates via one Redis `MGET` against `JudgeStatusCache`, excluding entries whose matching `submission_judge_version` refreshed within `threshold_secs`.

#### Scenario: Recently rejudged historical submission is not flagged as stuck
- **WHEN** a submission created days ago is rejudged (refreshing `updated_at` to now and incrementing `judge_version`)
- **THEN** `GET /api/admin/monitor/stuck-submissions` does not include that submission and `stuck_count` excludes it

#### Scenario: Actively progressing long-running submission is excluded by Redis freshness cross-check
- **WHEN** a submission's `submission.updated_at` in PostgreSQL is older than `threshold_secs`, but Redis `JudgeStatusCache` holds a matching `submission_judge_version` updated within `threshold_secs`
- **THEN** `GET /api/admin/monitor/stuck-submissions` excludes that submission as actively progressing
