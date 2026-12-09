# Spec Delta

## ADDED Requirements

### Requirement: Sessions carry login audit metadata and support ZSET-backed online listing
`AuthSession` MUST support optional `login_ip` and `login_at` metadata captured at login, and `SessionStore` MUST provide paginated listing of active online sessions sourced exclusively from `RedisKey::OnlineTokenIndex` (pruning expired entries via `ZREMRANGEBYSCORE`, never using `KEYS *`) returning remaining TTL alongside each active session.

#### Scenario: Listing active online sessions excludes expired tokens without KEYS scan
- **WHEN** multiple users hold active sessions with `login_ip` and `login_at` recorded and one session has expired
- **THEN** listing online sessions prunes expired index entries, returns only active sessions with their `login_ip`, `login_at`, and positive remaining TTL, and does not invoke Redis `KEYS`
