# monitor-observability Delta Specification

## MODIFIED Requirements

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
