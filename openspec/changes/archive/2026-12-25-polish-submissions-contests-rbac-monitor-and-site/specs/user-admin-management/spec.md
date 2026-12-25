## MODIFIED Requirements

### Requirement: Admin user updates enforce hierarchy, revoke affected sessions immediately, and forbid user deletion
`PUT /api/admin/users/{id}` MUST require `user:update`, enforce `sysadmin(5)>admin(4)>problem_editor(3)>teacher(2)>collaborator(1)>user(0)` (`unknown=0`, enabled actor rank `>=` target max rank across all bound roles including disabled), project `AdminUserDto.max_role_rank` without altering public profiles or actor perms, enforce mutually exclusive `reset_password`/`reset_password_mode`, protect the last `sysadmin`, audit, revoke sessions, and forbid deletion.

#### Scenario: Disabling or resetting password revokes the target user's active session immediately
- **WHEN** an authorized actor disables user U or resets user U's password via `PUT /api/admin/users/{id}`
- **THEN** user U's active session is immediately revoked in `SessionStore` and `RedisKey::UserProfile(U)` is invalidated
- **AND** subsequent requests carrying user U's revoked old cookie fail with HTTP 401 (`ErrorCode::AuthTokenExpired`), while unauthenticated requests without a cookie fail with HTTP 401 (`ErrorCode::AuthUnauthorized`)

#### Scenario: Resetting to server fixed initial password enforces restricted first change without credential disclosure
- **WHEN** an authorized actor submits `reset_password_mode = OWNER_DEFAULT` (with `reset_password` omitted) to `PUT /api/admin/users/{id}`
- **THEN** the API hashes the restricted server-configured initial password, sets `password_initialized = false` and `must_change_initial_password = true`, revokes active sessions, and returns `AdminUserDto` without echoing any credential
- **AND** subsequent login with the initial password issues a restricted first-change session until changed, while unavailable config returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing DB or revoking sessions

#### Scenario: Non-sysadmin cannot modify an admin or sysadmin account
- **WHEN** an `admin` attempts to update a `sysadmin` target, OR a `teacher`/`problem_editor` attempts to update a higher-ranked target (including multi-role `[user, problem_editor]` or a target holding an enabled low role plus a disabled higher-rank role), OR an actor lacking `user:update` attempts to update an equal-or-lower target via `PUT /api/admin/users/{id}`
- **THEN** the API rejects the request with HTTP 403 (`ErrorCode::PermForbidden`) without modifying the database or revoking sessions
- **AND** `GET /api/admin/users` projects `AdminUserDto.max_role_rank` from all bound target roles (leaving public `GET /api/users/{id}` enabled-only) so UI guards match backend enforcement

#### Scenario: Role hierarchy permits editing users of equal or lower maximum rank
- **WHEN** a `teacher` with `user:update` updates a `user`, `collaborator`, unknown-role (`rank=0`), or another `teacher`, OR an `admin` with `user:update` updates another `admin` or lower-ranked user via `PUT /api/admin/users/{id}`
- **THEN** the update succeeds under normal validation, operation auditing, profile cache invalidation, and session revocation rules
