# user-security-audit Specification

## Purpose

Define Rhenium's administrative online-session controls, cursor-paginated login audit logs, and per-user IP login strategy and canonical CIDR whitelist management.

## Requirements

### Requirement: Online session administration lists and revokes sessions without Redis KEYS scans
`GET /api/admin/online-users` MUST require `online:view`, deserialize flat `page` and `page_size` via `axum::extract::Query` (rejecting unknown parameters), and return paginated active sessions (`user_id`, `username`, `roles`, `login_ip`, `login_at`, TTL) from the `RedisKey::OnlineTokenIndex` ZSET without `KEYS *`. `DELETE /api/admin/online-users/{user_id}` MUST require `online:delete`, immediately revoke the session, and record `operation_log`.

#### Scenario: Admin queries online users with numeric pagination parameters
- **WHEN** an admin with `online:view` requests `GET /api/admin/online-users?page=1&page_size=10`
- **THEN** the API deserializes `page = 1` and `page_size = 10` without query string type errors and returns HTTP 200 with paginated active sessions

#### Scenario: Kicking an online user immediately invalidates their session
- **WHEN** an admin with `online:delete` calls `DELETE /api/admin/online-users/{user_id}`
- **THEN** the target user's session is immediately removed from `SessionStore` and `OnlineTokenIndex`, and an `operation_log` row is recorded

### Requirement: Login audit logs support cursor pagination and daily summary counts without geo-IP lookup
`GET /api/admin/login-logs` MUST require `login_log:view`, deserialize flat optional `cursor`, `size`, `username`, `ip`, and `is_success` via `axum::extract::Query` (rejecting unknown parameters), and return `CursorPageQuery`-paginated `login_log` rows ordered by `id DESC` with raw `ip` and `user_agent` without geo-IP lookup. `GET /api/admin/login-logs/stats` MUST require `login_log:view` and return today's UTC success and failure counts.

#### Scenario: Querying login logs with cursor pagination
- **WHEN** an admin with `login_log:view` requests `GET /api/admin/login-logs?size=10&is_success=true`
- **THEN** the API deserializes `size = 10` and `is_success = true` without query string type errors and returns at most 10 records ordered by `id DESC` along with `has_more` and `next_cursor`

### Requirement: Per-user IP login strategies enforce canonical CIDRs and evaluate expiry live
`GET /api/admin/users/{id}/ip-strategy` MUST require `whitelist:view`. Strategy updates and batch imports MUST require `whitelist:manage`, validate canonical CIDRs (zero host bits; bare IPs normalized to `/32` or `/128`), and persist strategy, whitelist, and `operation_log` atomically. Login MUST evaluate strategy expiry live (`is_enabled && (expire_at IS NULL || expire_at > now)`).

#### Scenario: Rejecting non-canonical CIDR with non-zero host bits
- **WHEN** an admin submits `192.168.1.5/24` to `PUT /api/admin/users/{id}/ip-strategy`
- **THEN** the API rejects the request with HTTP 400 (`ErrorCode::ValidationFailed`) and writes no partial records

#### Scenario: Expired IP strategy allows login without waiting for a cron job
- **WHEN** a user has `user_ip_strategy.is_enabled = true` and `expire_at <= now` with `ipv4_mode = 'DENY_ALL'`
- **THEN** login evaluates the strategy as expired/inactive in real time and permits login from a valid IPv4 address
