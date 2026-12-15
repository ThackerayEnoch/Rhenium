# RBAC Authorization Specification

## Purpose

Define Rhenium's flat API permission authorization model, super-admin bypass, resource ownership guards, declarative route-layer RBAC middleware, and idempotent RBAC seed data requirements.

## Requirements

### Requirement: PolicyGuard enforces flat API permission codes and super-admin bypass
`PolicyGuard` MUST evaluate flat `module:action[:scope]` permission codes with exact matching, prefix matching (e.g., `problem:view:all` satisfies prefix `problem:view`), and explicit `sysadmin` role bypass, returning `ErrorCode::PermForbidden` (HTTP 403) when denied.

#### Scenario: Exact and prefix permission checks
- **WHEN** a session holds `problem:view:all`
- **THEN** `PolicyGuard` allows both exact `problem:view:all` and prefix `problem:view` checks
- **AND** denies unrelated permission `problem:update` with `ErrorCode::PermForbidden`

#### Scenario: SysAdmin bypass
- **WHEN** a session includes the `sysadmin` role
- **THEN** `PolicyGuard` permits protected permission checks without requiring explicit enumeration of every code

### Requirement: PolicyGuard enforces resource ownership or override permission
`PolicyGuard::require_owner_or_permission` MUST allow access when the authenticated user matches the resource owner ID or holds the specified override permission (or `sysadmin`), and MUST otherwise return `ErrorCode::PermResourceOwnershipRequired` (HTTP 403).

#### Scenario: Non-owner without override permission
- **WHEN** user A attempts to access or modify a resource owned by user B without the override permission
- **THEN** `PolicyGuard` denies access with `ErrorCode::PermResourceOwnershipRequired`

### Requirement: Route-layer RBAC middleware guards admin and permission-scoped routes
The authentication module MUST provide declarative Axum middleware guarding routes by required permission or permission prefix, returning `401 AuthUnauthorized` when no session is present and `403 PermForbidden` when the session lacks the required permission.

#### Scenario: Authenticated non-admin requests an admin-guarded route
- **WHEN** an authenticated `user` without `monitor:view` requests `/api/admin/monitor/system`
- **THEN** the handler does not execute
- **AND** the client receives HTTP 403 with `ErrorCode::PermForbidden` in the standard JSON envelope

### Requirement: RBAC seed script idempotently populates baseline permissions and role bindings
`db/seed/001_init_rbac_languages.sql` MUST idempotently seed baseline flat API `permission` entries and `role_permission` bindings for the 6 system roles so repeated runs succeed without duplicates.

#### Scenario: Re-running the RBAC seed script
- **WHEN** `db/seed/001_init_rbac_languages.sql` is executed more than once
- **THEN** all `role`, `permission`, and `role_permission` inserts remain idempotent via `ON CONFLICT DO NOTHING`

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

### Requirement: Admin RBAC management enforces multi-role assignment, hierarchy protection, and immediate revocation
Admin RBAC endpoints MUST support listing roles and immutable permissions, updating non-`sysadmin` role-permission bindings, viewing role members, and replacing a user's multi-role set. Only `sysadmin` may assign or revoke `sysadmin`/`admin`; removing the last active `sysadmin` MUST be rejected. Every RBAC mutation MUST write `operation_log` and immediately revoke active sessions for all affected users.

#### Scenario: Assigning or modifying roles revokes affected user sessions immediately
- **WHEN** an admin updates a user's assigned roles via `PUT /api/admin/users/{id}/roles` or updates a role's permissions via `PUT /api/admin/roles/{id}/permissions`
- **THEN** all users whose effective roles or permissions changed have their active Redis sessions immediately revoked
- **AND** an `operation_log` record is persisted in the same database transaction

#### Scenario: Stripping the last sysadmin or escalating without sysadmin role is rejected
- **WHEN** a non-`sysadmin` attempts to assign or remove the `admin` or `sysadmin` role, or any actor attempts to remove `sysadmin` from the last remaining active `sysadmin` user
- **THEN** the API rejects the operation with HTTP 403 (`ErrorCode::PermForbidden`) or HTTP 400 (`ErrorCode::BadRequest`) without modifying `user_role`
