## MODIFIED Requirements

### Requirement: Admin user updates enforce hierarchy, revoke affected sessions immediately, and forbid user deletion
`PUT /api/admin/users/{id}` MUST require `user:update`, enforce role hierarchy and editor/teacher restrictions against all target bindings, protect the last sysadmin, audit edits, revoke affected sessions, and forbid deletion. `AdminUserDto` MUST include caller-specific `can_update` and full-binding `max_role_rank`. The role order is `sysadmin(5)>admin(4)>problem_editor(3)>teacher(2)>collaborator(1)>user(0)` with unknown rank 0.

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
- **AND** the list returns `can_update = false` and computes `max_role_rank` from all target bindings, including disabled roles, while its role badges show enabled roles

#### Scenario: Role hierarchy permits editing users of equal or lower maximum rank
- **WHEN** a `teacher` with `user:update` updates a `user`, `collaborator`, unknown-role (`rank=0`), or another `teacher`, OR an `admin` with `user:update` updates another `admin` or lower-ranked user via `PUT /api/admin/users/{id}`
- **THEN** the update succeeds under normal validation, operation auditing, profile cache invalidation, and session revocation rules

#### Scenario: Pure problem editors and teachers cannot edit each other's accounts
- **WHEN** an actor different from the target has rank below 4 and holds `problem_editor` without `teacher` or `teacher` without `problem_editor`, and the target has the opposing role among all bindings, including disabled roles
- **THEN** the API rejects the update with `PermForbidden`
- **AND** eligible same-rank edits, actors holding both roles, and edits by `admin` or `sysadmin` remain subject to the base hierarchy, permission check, and existing validation
- **AND** the restrictions permit editing one's own basic information subject to the existing account safeguards

#### Scenario: Identical enabled badges can have different account edit permissions
- **WHEN** a pure problem editor lists a single-role editor and another editor also bound to a disabled teacher role
- **THEN** both rows have only the editor badge and `max_role_rank = 3`, but only the single-role editor has `can_update = true` and can be updated
- **AND** when the teacher role is enabled and the caller holds both roles, the base hierarchy permits editing both targets, while a reader without `user:update` receives `can_update = false` for both

#### Scenario: Administrative mutation responses carry the same edit eligibility
- **WHEN** an operator gets an `AdminUserDto` from the list, single creation, batch import, or account update
- **THEN** `can_update` reflects the caller's permission and role policy for that target, and PUT rechecks authorization in the write transaction

#### Scenario: Payload and public account boundaries remain enforced
- **WHEN** the caller submits both password reset fields or reads the public account profile
- **THEN** the update rejects the conflicting input and the public profile preserves its existing fields and permissions
