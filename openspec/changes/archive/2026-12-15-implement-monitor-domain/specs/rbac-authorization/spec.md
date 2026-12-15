## MODIFIED Requirements

### Requirement: Route-layer RBAC middleware guards admin and permission-scoped routes
The authentication module MUST provide declarative Axum middleware guarding routes by required permission or permission prefix, returning `401 AuthUnauthorized` when no session is present and `403 PermForbidden` when the session lacks the required permission.

#### Scenario: Authenticated non-admin requests an admin-guarded route
- **WHEN** an authenticated `user` without `monitor:view` requests `/api/admin/monitor/system`
- **THEN** the handler does not execute
- **AND** the client receives HTTP 403 with `ErrorCode::PermForbidden` in the standard JSON envelope

### Requirement: Active permission catalog excludes permanently disallowed deletion permissions
The flat API permission catalog in `rhenium-auth` and `db/seed/001_init_rbac_languages.sql` MUST exclude `user:delete`, `problem:delete`, and `contest:delete`, maintaining 38 active codes (adding `monitor:manage` alongside `monitor:view`). `collaborator` MUST remain read-only on problems; `teacher` MUST retain `tag:manage` without `:all` problem scopes; `admin` and `problem_editor` MUST receive `:all` problem/testcase scopes; `sysadmin` and `admin` MUST hold `monitor:manage`.

#### Scenario: Permission catalog anti-drift verification
- **WHEN** the RBAC permission constants are validated against `db/seed/001_init_rbac_languages.sql`
- **THEN** all 38 active permission codes match 1-to-1 and none of `user:delete`, `problem:delete`, or `contest:delete` appear

#### Scenario: Role scope boundaries prevent unauthorized cross-author edits
- **WHEN** `db/seed/001_init_rbac_languages.sql` seeds role bindings
- **THEN** `collaborator` holds `problem:view:all` without `problem:update`
- **AND** `teacher` holds `problem:update`, `problem:testcase:manage`, and `tag:manage` without `problem:update:all` or `problem:testcase:manage:all`
- **AND** `problem_editor` and `admin` hold `problem:update:all` and `problem:testcase:manage:all`

#### Scenario: Monitor read and write permissions are separated
- **WHEN** `db/seed/001_init_rbac_languages.sql` seeds role bindings
- **THEN** `sysadmin` and `admin` hold both `monitor:view` and `monitor:manage`
- **AND** non-admin roles do not hold `monitor:manage`
