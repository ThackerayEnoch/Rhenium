# user-security-audit Specification

## Purpose

Define Rhenium's administrative online-session controls, cursor-paginated login audit logs, and per-user IP login strategy and canonical CIDR whitelist management.

## Requirements

### Requirement: Online session administration lists and revokes sessions without Redis KEYS scans
`GET /api/admin/online-users` MUST require `online:view`, deserialize flat `page`/`page_size` (rejecting unknown params), and return `OnlineUsersPageDto` (`items` with `nickname`, `roles`, `login_ip`, `login_at`, `ttl_secs`, plus global `online_admin_count` and `token_ttl_secs`) from `OnlineTokenIndex` without `KEYS *`. `DELETE /api/admin/online-users/{user_id}` MUST require `online:delete`, immediately revoke the session, and record `operation_log`.

#### Scenario: Admin queries online users with numeric pagination parameters
- **WHEN** an admin with `online:view` requests `GET /api/admin/online-users?page=1&page_size=10` while >256 active sessions span multiple chunks with vanished/corrupt entries, concurrent renewals or logouts, or an expired snapshot mid-scan
- **THEN** the API atomically snapshots `OnlineTokenIndex` with a finite TTL and initial cardinality `N` (returning empty 200 when `N = 0` without leaking keys), verifies every 256-entry chunk returns `min(256, N - offset)` entries (retrying once or failing explicitly rather than returning a partial 200), filters live `LoginToken` entries per chunk, and computes `total`, `total_pages`, `online_admin_count`, and duplicate-free sliced `items` from that single valid set without `KEYS *`
- **AND** each returned item carries batch-loaded `nickname` (falling back to `username` if absent) alongside configured `token_ttl_secs`

#### Scenario: Kicking an online user immediately invalidates their session
- **WHEN** an admin with `online:delete` calls `DELETE /api/admin/online-users/{user_id}`
- **THEN** the target user's session is immediately removed from `SessionStore` and `OnlineTokenIndex`, and an `operation_log` row is recorded

### Requirement: Login audit logs support cursor pagination and daily summary counts without geo-IP lookup
`GET /api/admin/login-logs` MUST require `login_log:view`, deserialize flat optional `cursor`, `size`, `username`, `ip`, and `is_success` via `axum::extract::Query` (rejecting unknown parameters), and return `CursorPageQuery`-paginated `login_log` rows ordered by `id DESC` with raw `ip` and `user_agent` without geo-IP lookup. `GET /api/admin/login-logs/stats` MUST require `login_log:view` and return today's UTC success and failure counts.

#### Scenario: Querying login logs with cursor pagination
- **WHEN** an admin with `login_log:view` requests `GET /api/admin/login-logs?size=10&is_success=true`
- **THEN** the API deserializes `size = 10` and `is_success = true` without query string type errors and returns at most 10 records ordered by `id DESC` along with `has_more` and `next_cursor`

### Requirement: Per-user IP login strategies enforce canonical CIDRs and evaluate expiry live

`GET /api/admin/users/{id}/ip-strategy` MUST require `whitelist:view`. Strategy writes and batch preview/import MUST require `whitelist:manage`. Writes MUST validate canonical CIDRs (zero host bits; bare IPs normalized to /32 or /128) and persist strategy, whitelist and operation audit atomically. Login MUST evaluate expiry live (`is_enabled && (expire_at IS NULL || expire_at > now)`) using a consistent view of the policy and its whitelist.

#### Scenario: Rejecting non-canonical CIDR with non-zero host bits

- **WHEN** an admin submits `192.168.1.5/24` to `PUT /api/admin/users/{id}/ip-strategy`
- **THEN** the API rejects the request with HTTP 400 (`ErrorCode::ValidationFailed`) and writes no partial records

#### Scenario: Expired IP strategy allows login without waiting for a cron job

- **WHEN** a user has `is_enabled = true` and `expire_at <= now` with IPv4 mode DENY_ALL
- **THEN** login treats the strategy as expired and permits a valid IPv4 login when other login conditions pass

#### Scenario: A complete policy version governs new login attempts

- **WHEN** a write changes a strategy and its whitelist together
- **THEN** each login policy evaluation sees one complete committed version, with evaluations starting after the commit using the new state
- **AND** pre-existing sessions remain subject to their current session rules and login policy evaluation uses the request's effective client IP

### Requirement: A scoped paginated API lists saved login IP strategies

`GET /api/admin/ip-strategies` MUST require `whitelist:view` and return saved strategy rows and total counts using flat pagination and optional keyword and status filters. Rows MUST be ordered by user ID ascending. The list MUST expose only required identity, strategy settings and CIDR counts. Full CIDRs remain available through the authorized detail route.

#### Scenario: An authorized operator filters a page

- **WHEN** a reader supplies valid `page`, `page_size`, an optional case-insensitive literal username or nickname prefix, or a named status `enabled`, `disabled`, or `expired`
- **THEN** the API returns only matching stored policies, one item per user, with matching total and stable ID ordering
- **AND** a disabled record counts as disabled even when its expiry has passed, an expired enabled record counts as expired at equality, and an out-of-range page returns no items with the matching total

#### Scenario: Access or query validation fails

- **WHEN** an unauthenticated caller or a caller with only `whitelist:manage` requests the list
- **THEN** the API returns 401 or 403 respectively without list contents
- **AND** an authorized query with invalid page, page size outside 1–100, an unknown parameter or an invalid filter returns 400

### Requirement: Disabling and resetting an IP strategy retain its record

An authorized operator MUST be able to disable a saved policy or reset both families to ALLOW_ALL with ALL scope. Disable MUST preserve all settings other than enabled status. Reset MUST leave the selected policy disabled with no expiry, retaining its remark and CIDRs as inactive configuration. No hard-delete strategy operation SHALL be exposed.

#### Scenario: A saved policy is reset and later inspected

- **WHEN** a permitted operator confirms a reset for a saved policy
- **THEN** the row remains available in disabled results with its remark and CIDRs, both modes ALLOW_ALL, scope ALL and no expiry
- **AND** the policy itself imposes no restriction on subsequent login

#### Scenario: A confirmed action uses a stale policy version

- **WHEN** a conditional update includes a previously read `updated_at` and the saved policy has since changed
- **THEN** the operation returns 409 without overwriting the newer configuration or recording a successful change

### Requirement: A new IP strategy can be created only when no strategy exists

The existing strategy PUT MUST support an explicit `create_only` condition, separate from a versioned update. The condition MUST be evaluated atomically with the write. Requests omitting both conditions MUST retain upsert behavior.

#### Scenario: Two operators create the first strategy concurrently

- **WHEN** two authorized requests with `create_only: true` target the same existing user without a saved strategy
- **THEN** one request succeeds and the other returns HTTP 409 `IP_STRATEGY_VERSION_CONFLICT`
- **AND** the winning policy, CIDRs and audit entry are preserved, and the losing request creates no audit entry for a successful change

#### Scenario: Older requests retain their upsert behavior

- **WHEN** an authorized caller sends the current PUT without `create_only` or `expected_updated_at`
- **THEN** it can create or update the target strategy as before
- **AND** a separate request specifying both `create_only: true` and `expected_updated_at` is rejected with 400
