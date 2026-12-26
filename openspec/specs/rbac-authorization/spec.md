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
The flat API permission catalog in `rhenium-auth` and `db/seed/001_init_rbac_languages.sql` MUST exclude `user:delete`, `problem:delete`, and `contest:delete`, maintaining 38 active codes and the approved baseline grants for all six built-in roles.

#### Scenario: Permission catalog anti-drift verification
- **WHEN** the RBAC permission constants are validated against the seed
- **THEN** all 38 active permission codes match 1-to-1 and none of `user:delete`, `problem:delete`, or `contest:delete` appear

#### Scenario: Built-in roles receive their exact default grants
- **WHEN** a fresh database is seeded
- **THEN** `sysadmin` receives all 38 permissions and retains its bypass
- **AND** `admin` receives 35, excluding `role:update`, `perm:view`, and `perm:manage`
- **AND** `problem_editor` receives 33, excluding `system_config:update`, `role:assign`, `role:update`, `perm:view`, and `perm:manage`
- **AND** `teacher` receives 21, adding `system_config:view`, `role:view`, and `role:assign` to the previous 18 without receiving `role:view:all`, `problem:update:all`, `problem:testcase:manage:all`, or `contest:update:all`
- **AND** `collaborator` receives nine including `system_config:view` and `problem:view:all`, without `problem:update`
- **AND** `user` retains `user:update:nickname`, `problem:view`, `contest:view`, and `notice:view`

#### Scenario: Role scope boundaries prevent unauthorized cross-author edits
- **WHEN** an actor relies on the baseline grants to edit another author's problem, testcase, or contest
- **THEN** the appropriate cross-author permission is available by default to `sysadmin`, `admin`, and `problem_editor`
- **AND** the teacher author-scoped grants do not bypass resource ownership

#### Scenario: Monitor read and write permissions are separated
- **WHEN** the seed populates role bindings
- **THEN** `sysadmin`, `admin`, and `problem_editor` receive both `monitor:view` and `monitor:manage`
- **AND** `teacher`, `collaborator`, and `user` receive neither by default

### Requirement: Admin RBAC management enforces multi-role assignment, hierarchy protection, and immediate revocation
Admin RBAC endpoints MUST retain scoped role and permission reads and updates. Role replacement MUST check current actor authority and all target bindings inside the transaction, validate requested roles, protect the last active `sysadmin`, persist an operation log, and revoke affected sessions. A session's effective `sysadmin`, `admin`, or `teacher` role MUST be present for assignment, in addition to the `role:assign` permission or sysadmin bypass.

#### Scenario: System administrators and administrators operate within their assignment authority
- **WHEN** a `sysadmin` submits an enabled nonempty role set
- **THEN** any target and any enabled role are eligible subject to last-active-`sysadmin` protection
- **AND** a non-sysadmin `admin` is permitted only if the target's current and requested roles both have maximum rank at most 3, counting disabled target bindings

#### Scenario: Teachers change only teacher membership for other eligible users
- **WHEN** an enabled `teacher` with `role:assign` and without `sysadmin` or `admin` submits a role set for another user whose current and requested role codes are limited to `teacher`, `collaborator`, and `user`
- **THEN** the API permits an unchanged set, adding only `teacher`, removing only `teacher` when other roles remain, or replacing a sole `teacher` binding with `user`
- **AND** duplicate role IDs and request order do not alter set comparison

#### Scenario: Self-edits, unknown or high-rank bindings, and excess teacher changes are rejected
- **WHEN** a teacher covered by the limited assignment policy targets themselves, encounters an unknown or higher-rank role in either set, or requests any other change, or an actor without an eligible role attempts assignment
- **THEN** the API returns `PermForbidden` without changing bindings or revoking sessions
- **AND** self-assignment under the limited policy includes the message “不能修改自己的角色”

#### Scenario: Assigning or modifying roles revokes affected user sessions immediately
- **WHEN** an eligible actor successfully replaces user roles or updates allowed role permissions
- **THEN** the operation is audited and affected users' sessions are revoked under the existing cache epoch and outbox protocol

#### Scenario: Stripping the last sysadmin or escalating without sysadmin role is rejected
- **WHEN** a role replacement would remove the last active `sysadmin`, or an actor other than a sysadmin attempts to assign or remove `admin` or `sysadmin`
- **THEN** the API rejects the replacement and leaves bindings and sessions unchanged
