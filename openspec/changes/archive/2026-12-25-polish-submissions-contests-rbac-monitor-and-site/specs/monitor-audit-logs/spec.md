## MODIFIED Requirements

### Requirement: Operation audit log endpoint provides cursor-paginated filtered administrative history
`GET /api/admin/monitor/operation-logs` MUST require `monitor:view`, support `id DESC` cursor pagination (`cursor`, `size` 1..=100 default 20), filter by `user_id`, `op_type`, `target_type`, `target_id`, and `is_success`, and left-join `user_account` to include the actor's `username` and `nickname`.

#### Scenario: Filtering operation logs by target entity
- **WHEN** an admin holding `monitor:view` requests `GET /api/admin/monitor/operation-logs?target_type=system_error_log&size=20`
- **THEN** the response returns matching `operation_log` rows ordered by `id DESC` with resolved actor `username`, actor `nickname` (nullable when absent), and cursor metadata
