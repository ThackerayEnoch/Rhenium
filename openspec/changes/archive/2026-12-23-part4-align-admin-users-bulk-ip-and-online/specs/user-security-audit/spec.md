## MODIFIED Requirements

### Requirement: Online session administration lists and revokes sessions without Redis KEYS scans
`GET /api/admin/online-users` MUST require `online:view`, deserialize flat `page`/`page_size` (rejecting unknown params), and return `OnlineUsersPageDto` (`items` with `nickname`, `roles`, `login_ip`, `login_at`, `ttl_secs`, plus global `online_admin_count` and `token_ttl_secs`) from `OnlineTokenIndex` without `KEYS *`. `DELETE /api/admin/online-users/{user_id}` MUST require `online:delete`, immediately revoke the session, and record `operation_log`.

#### Scenario: Admin queries online users with numeric pagination parameters
- **WHEN** an admin with `online:view` requests `GET /api/admin/online-users?page=1&page_size=10` while >256 active sessions span multiple chunks with vanished/corrupt entries, concurrent renewals or logouts, or an expired snapshot mid-scan
- **THEN** the API atomically snapshots `OnlineTokenIndex` with a finite TTL and initial cardinality `N` (returning empty 200 when `N = 0` without leaking keys), verifies every 256-entry chunk returns `min(256, N - offset)` entries (retrying once or failing explicitly rather than returning a partial 200), filters live `LoginToken` entries per chunk, and computes `total`, `total_pages`, `online_admin_count`, and duplicate-free sliced `items` from that single valid set without `KEYS *`
- **AND** each returned item carries batch-loaded `nickname` (falling back to `username` if absent) alongside configured `token_ttl_secs`

#### Scenario: Kicking an online user immediately invalidates their session
- **WHEN** an admin with `online:delete` calls `DELETE /api/admin/online-users/{user_id}`
- **THEN** the target user's session is immediately removed from `SessionStore` and `OnlineTokenIndex`, and an `operation_log` row is recorded
