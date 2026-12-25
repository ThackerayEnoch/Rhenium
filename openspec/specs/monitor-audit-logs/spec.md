# monitor-audit-logs Specification

## Purpose

Define administrative query and resolution workflows for `system_error_log` and cursor-paginated filtered queries for `operation_log` under `/api/admin/monitor`.

## Requirements

### Requirement: System error log list and detail endpoints support cursor pagination, filtering, and trace correlation
`GET /api/admin/monitor/errors` MUST require `monitor:view`, support `id DESC` cursor pagination (`size` 1..=100, default 20), filter by `service`, `level`, `is_resolved`, `trace_id`, and `error_code`, omit `detail` on list items, and return `unresolved_count`. `GET /api/admin/monitor/errors/{id}` MUST require `monitor:view` and return full `detail` and `context`, or HTTP 404 `ErrorCode::ErrorLogNotFound` when missing.

#### Scenario: Filtering system error logs by trace_id and viewing full detail
- **WHEN** an admin holding `monitor:view` queries `GET /api/admin/monitor/errors?trace_id=req-123`
- **THEN** only matching summary records without `detail` are returned alongside `unresolved_count`
- **AND** requesting `GET /api/admin/monitor/errors/{id}` returns the full `detail` and `context` JSONB

#### Scenario: Missing error log returns ErrorLogNotFound
- **WHEN** an admin requests `GET /api/admin/monitor/errors/999999` for a non-existent record
- **THEN** the endpoint returns HTTP 404 with `ErrorCode::ErrorLogNotFound`

### Requirement: Resolving single or batched system error logs requires monitor:manage and records operation_log atomically
`PATCH /api/admin/monitor/errors/{id}/resolve` and `POST /api/admin/monitor/errors/resolve-batch` MUST enforce `monitor:manage` at middleware (before pool extraction) and handler layers. Single resolve returns `404 ErrorLogNotFound` if absent. Batch resolve MUST accept either `ids` (`1..=500`) OR scoped filters (`service`/`level`/`error_code`/`before`), rejecting mixed/unscoped input with `400 ValidationFailed`, and writing `operation_log` in the same transaction.

#### Scenario: Read-only monitor viewer cannot resolve error logs
- **WHEN** an authenticated caller holding `monitor:view` without `monitor:manage` calls `PATCH /api/admin/monitor/errors/1/resolve` or `POST /api/admin/monitor/errors/resolve-batch`
- **THEN** route middleware rejects the request with HTTP 403 `ErrorCode::PermForbidden` before database pool extraction

#### Scenario: Unscoped or mixed batch resolve payload is rejected
- **WHEN** a caller holding `monitor:manage` sends `POST /api/admin/monitor/errors/resolve-batch` with neither `ids` nor any filter predicate, or mixes `ids` with `service`
- **THEN** the endpoint rejects the request with HTTP 400 `ErrorCode::ValidationFailed` without modifying `system_error_log`

#### Scenario: Scoped batch resolution updates matching rows and records one operation_log atomically
- **WHEN** an admin holding `monitor:manage` resolves unresolved `judger` errors before a timestamp via `POST /api/admin/monitor/errors/resolve-batch`
- **THEN** matching rows update `is_resolved` and one `operation_log` record capturing the scope and `affected_count` is committed in the same transaction

### Requirement: Operation audit log endpoint provides cursor-paginated filtered administrative history
`GET /api/admin/monitor/operation-logs` MUST require `monitor:view`, support `id DESC` cursor pagination (`cursor`, `size` 1..=100 default 20), filter by `user_id`, `op_type`, `target_type`, `target_id`, and `is_success`, and left-join `user_account` to include the actor's `username` and `nickname`.

#### Scenario: Filtering operation logs by target entity
- **WHEN** an admin holding `monitor:view` requests `GET /api/admin/monitor/operation-logs?target_type=system_error_log&size=20`
- **THEN** the response returns matching `operation_log` rows ordered by `id DESC` with resolved actor `username`, actor `nickname` (nullable when absent), and cursor metadata
