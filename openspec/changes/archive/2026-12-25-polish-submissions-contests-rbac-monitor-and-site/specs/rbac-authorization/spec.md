## MODIFIED Requirements

### Requirement: Active permission catalog excludes permanently disallowed deletion permissions
The flat API permission catalog in `rhenium-auth` and `db/seed/001_init_rbac_languages.sql` MUST exclude `user:delete`, `problem:delete`, and `contest:delete`, maintaining 38 active codes. `collaborator` stays read-only on problems; `teacher` holds `user:update` and `tag:manage` without `role:assign` or `:all` problem scopes; `admin` holds `role:assign`, `:all` problem/testcase scopes, and `monitor:manage`.

#### Scenario: Permission catalog anti-drift verification
- **WHEN** the RBAC permission constants are validated against `db/seed/001_init_rbac_languages.sql`
- **THEN** all 38 active permission codes match 1-to-1 and none of `user:delete`, `problem:delete`, or `contest:delete` appear

#### Scenario: Role scope boundaries prevent unauthorized cross-author edits
- **WHEN** `db/seed/001_init_rbac_languages.sql` seeds role bindings
- **THEN** `collaborator` holds `problem:view:all` without `problem:update`
- **AND** `teacher` holds `user:update`, `problem:update`, `problem:testcase:manage`, and `tag:manage` without `role:assign`, `problem:update:all`, or `problem:testcase:manage:all`
- **AND** `admin` holds `role:assign`, and `problem_editor` and `admin` hold `problem:update:all` and `problem:testcase:manage:all`

#### Scenario: Monitor read and write permissions are separated
- **WHEN** `db/seed/001_init_rbac_languages.sql` seeds role bindings
- **THEN** `sysadmin` and `admin` hold both `monitor:view` and `monitor:manage`
- **AND** non-admin roles do not hold `monitor:manage`

### Requirement: Admin RBAC management enforces multi-role assignment, hierarchy protection, and immediate revocation
Admin RBAC endpoints MUST list roles/permissions, update non-`sysadmin` permissions, view members, and replace user roles. `PUT /api/admin/users/{id}/roles` MUST restrict actors to enabled `sysadmin`/`admin` with `role:assign`, check all bound target roles (including disabled `sysadmin`/`admin`), protect the last active `sysadmin`, write `operation_log`, and revoke sessions immediately.

#### Scenario: Assigning or modifying roles revokes affected user sessions immediately
- **WHEN** an enabled `sysadmin` or `admin` holding `role:assign` updates an allowed target user's assigned roles via `PUT /api/admin/users/{id}/roles` or a `sysadmin` updates a role's permissions via `PUT /api/admin/roles/{id}/permissions`
- **THEN** all users whose effective roles or permissions changed have their active Redis sessions immediately revoked
- **AND** an `operation_log` record is persisted in the same database transaction

#### Scenario: Stripping the last sysadmin or escalating without sysadmin role is rejected
- **WHEN** a non-`sysadmin` `admin` attempts to assign or remove `admin`/`sysadmin` or modify a target bound to `admin`/`sysadmin` (even if that high-rank role is disabled), OR any actor without enabled `sysadmin`/`admin` (even if custom-granted `role:assign`) calls `PUT /api/admin/users/{id}/roles`, OR any actor attempts to remove `sysadmin` from the last active `sysadmin`
- **THEN** the API rejects the operation with HTTP 403 (`ErrorCode::PermForbidden`) or HTTP 400 (`ErrorCode::BadRequest`) without modifying `user_role` or revoking sessions
