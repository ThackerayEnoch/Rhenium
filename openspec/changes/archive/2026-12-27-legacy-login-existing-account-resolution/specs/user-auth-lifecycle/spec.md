## MODIFIED Requirements

### Requirement: Legacy HUSTOJ login is policy-gated, isolated for removal, and enforces verifiable binding and session validity
`POST /api/auth/login/legacy` MUST live in removable `legacy_hustoj`, gated by `allow_legacy_login`, CSRF/same-origin checks, and IP limits before disk/MySQL access. It MUST verify a fresh `PHPSESSID` file, normalize its unique top-level HUSTOJ identity, and resolve in order by explicit binding, same-name local account, and atomic MySQL migration. Every resolved account MUST pass PostgreSQL account, IP, and session policy.

#### Scenario: Legacy login rejects immediately when policy is disabled or cross-site
- **WHEN** `auth.policy.allow_legacy_login` is `false` or the request carries `Sec-Fetch-Site: cross-site`
- **THEN** the API returns HTTP 403 (`ErrorCode::PermForbidden`) without touching `HUSTOJ_SESSION_DIR` or legacy MySQL

#### Scenario: Legacy login rejects invalid, expired, logged-out, malformed, or ambiguous session files
- **WHEN** `auth.policy.allow_legacy_login` is `true` and the `PHPSESSID` or session file is malformed, points to a symlink, exceeds 64 KiB, is empty or missing/null `UJNOJ_user_id` (logged out), has `mtime` older than `HUSTOJ_SESSION_MAX_AGE_SECS` (expired but uncollected), uses an unsupported serialization format, nests a spoofed key inside a string, or duplicates `UJNOJ_user_id`
- **THEN** the API rejects with HTTP 401 (`ErrorCode::AuthInvalidCredentials`) without creating an account or issuing a session and records a failed `login_log`

#### Scenario: An explicit binding takes precedence and can resolve to a system administrator
- **WHEN** a verified identity has a `legacy_hustoj_user_binding` row pointing to an existing `user_account`
- **THEN** the API resolves to that account, even if it holds a `sysadmin` role binding or a different account owns the normalized username, without querying MySQL

#### Scenario: A dangling explicit binding fails closed
- **WHEN** a verified identity has a binding row whose referenced account is absent
- **THEN** the API returns HTTP 401 (`AuthInvalidCredentials`) without attempting a username match, querying MySQL, rebinding, or issuing a session

#### Scenario: An eligible account with the same normalized username signs in directly
- **WHEN** the identity has no explicit binding and a local account owns the normalized username
- **AND** the account has neither a `sysadmin` role binding nor a binding to a different legacy identity
- **THEN** the API resolves to that account without querying MySQL or changing `legacy_hustoj_user_binding`
- **AND** it rechecks both exclusions in the session transaction after locking `user_account` with `FOR UPDATE`, before issuing a session

#### Scenario: A same-name account with a disqualifying binding is rejected
- **WHEN** a same-name account reached without an explicit binding holds a `sysadmin` role binding, including a disabled role, or is bound to a different legacy identity at resolution or at the transaction recheck
- **THEN** the API returns HTTP 409 (`UserAlreadyExists`) without issuing a session or changing bindings
- **AND** it logs `unbound_sysadmin_username_conflict` or `local_account_bound_to_other_legacy_user` as the reason

#### Scenario: Legacy login enforces verifiable binding and safe concurrent migration
- **WHEN** a verified identity has neither an explicit binding nor a same-name local account, and `LegacyUserSource` returns a matching non-defunct user whose `reg_time + 4 years` is in the future
- **THEN** the API atomically creates one `user_account` (`password_initialized = false`, `must_change_initial_password = false`, `{md5}`-compatible hash), its `user_statistics`, default `user` role and `mysql_on_demand` binding, and increments the `user_create` cache epoch
- **AND** duplicate email or student number conflicts use the existing savepoint fallback
- **AND** a concurrent username or legacy binding key conflict rolls back the attempt and checks the explicit binding again before applying the same-name account rules

#### Scenario: Legacy login enforces defunct, expiry, disabled, and IP policy boundaries
- **WHEN** an identity absent from both local lookups has no MySQL source configured
- **THEN** the API returns HTTP 401 (`AuthInvalidCredentials`) without creating an account or issuing a session
- **WHEN** on-demand MySQL lookup returns `defunct = 'Y'` or `reg_time + 4 years <= now`
- **THEN** the API returns HTTP 403 (`AuthAccountLocked`) with no account, statistics, role, binding, or cache epoch writes
- **WHEN** a resolved local account is disabled, has `expire_at <= now`, or is blocked by `user_ip_strategy`
- **THEN** the API returns HTTP 403 (`AuthAccountLocked` or `AuthIpBlocked`) without issuing a session
- **AND** these rejected attempts record a failed `login_log`

#### Scenario: Successful legacy login uses the shared session rules
- **WHEN** the resolved account passes its PostgreSQL account and IP checks
- **THEN** the API returns HTTP 200 with the session token only in the `HttpOnly` `Set-Cookie`, enforces configured single-login eviction, and records a successful `login_log`
