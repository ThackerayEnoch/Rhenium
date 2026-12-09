# Spec Delta

## MODIFIED Requirements

### Requirement: PolicyGuard enforces flat API permission codes and super-admin bypass
`PolicyGuard` MUST evaluate flat `module:action[:scope]` permission codes with exact matching, prefix matching (e.g., `problem:view:all` satisfies prefix `problem:view`), and explicit `sysadmin` role bypass, returning `ErrorCode::PermForbidden` (HTTP 403) when denied.

#### Scenario: Exact and prefix permission checks
- **WHEN** a session holds `problem:view:all`
- **THEN** `PolicyGuard` allows both exact `problem:view:all` and prefix `problem:view` checks
- **AND** denies unrelated permission `problem:update` with `ErrorCode::PermForbidden`

#### Scenario: SysAdmin bypass
- **WHEN** a session includes the `sysadmin` role
- **THEN** `PolicyGuard` permits protected permission checks without requiring explicit enumeration of every code

## ADDED Requirements

### Requirement: Active permission catalog excludes permanently disallowed deletion permissions
The flat API permission catalog in `rhenium-auth` and `db/seed/001_init_rbac_languages.sql` MUST NOT include `user:delete`, `problem:delete`, or `contest:delete`, maintaining 34 active flat API permission codes consistent between code and SQL seed.

#### Scenario: Permission catalog anti-drift verification
- **WHEN** the RBAC permission constants are validated against `db/seed/001_init_rbac_languages.sql`
- **THEN** all 34 active permission codes match 1-to-1 and none of `user:delete`, `problem:delete`, or `contest:delete` appear

### Requirement: Admin RBAC management enforces multi-role assignment, hierarchy protection, and immediate revocation
Admin RBAC endpoints MUST support listing roles and immutable permissions, updating non-`sysadmin` role-permission bindings, viewing role members, and replacing a user's multi-role set. Only `sysadmin` may assign or revoke `sysadmin`/`admin`; removing the last active `sysadmin` MUST be rejected. Every RBAC mutation MUST write `operation_log` and immediately revoke active sessions for all affected users.

#### Scenario: Assigning or modifying roles revokes affected user sessions immediately
- **WHEN** an admin updates a user's assigned roles via `PUT /api/admin/users/{id}/roles` or updates a role's permissions via `PUT /api/admin/roles/{id}/permissions`
- **THEN** all users whose effective roles or permissions changed have their active Redis sessions immediately revoked
- **AND** an `operation_log` record is persisted in the same database transaction

#### Scenario: Stripping the last sysadmin or escalating without sysadmin role is rejected
- **WHEN** a non-`sysadmin` attempts to assign or remove the `admin` or `sysadmin` role, or any actor attempts to remove `sysadmin` from the last remaining active `sysadmin` user
- **THEN** the API rejects the operation with HTTP 403 (`ErrorCode::PermForbidden`) or HTTP 400 (`ErrorCode::BadRequest`) without modifying `user_role`
