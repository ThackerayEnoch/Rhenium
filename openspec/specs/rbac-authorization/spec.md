# RBAC Authorization Specification

## Purpose

Define Rhenium's flat API permission authorization model, super-admin bypass, resource ownership guards, declarative route-layer RBAC middleware, and idempotent RBAC seed data requirements.

## Requirements

### Requirement: PolicyGuard enforces flat API permission codes and super-admin bypass
`PolicyGuard` MUST evaluate flat `module:action[:scope]` permission codes with exact matching, prefix matching (e.g., `problem:view:all` satisfies prefix `problem:view`), and explicit `sysadmin` role bypass, returning `ErrorCode::PermForbidden` (HTTP 403) when denied.

#### Scenario: Exact and prefix permission checks
- **WHEN** a session holds `problem:view:all`
- **THEN** `PolicyGuard` allows both exact `problem:view:all` and prefix `problem:view` checks
- **AND** denies unrelated permission `problem:delete` with `ErrorCode::PermForbidden`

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
- **WHEN** an authenticated `user` without `monitor:view` requests `/api/admin/monitor/ping`
- **THEN** the handler does not execute
- **AND** the client receives HTTP 403 with `ErrorCode::PermForbidden` in the standard JSON envelope

### Requirement: RBAC seed script idempotently populates baseline permissions and role bindings
`db/seed/001_init_rbac_languages.sql` MUST idempotently seed baseline flat API `permission` entries and `role_permission` bindings for the 6 system roles so repeated runs succeed without duplicates.

#### Scenario: Re-running the RBAC seed script
- **WHEN** `db/seed/001_init_rbac_languages.sql` is executed more than once
- **THEN** all `role`, `permission`, and `role_permission` inserts remain idempotent via `ON CONFLICT DO NOTHING`
