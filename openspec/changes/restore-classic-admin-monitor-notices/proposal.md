# Proposal

## Why

V08A–V08C restored user, problem, and contest administration, while the mounted legacy administration dashboard and notice manager remain unavailable in the classic frontend. Restoring these pages completes the next approved V08 slice using Rhenium's existing monitoring, audit, and notice contracts.

## What Changes

- Migrate the mounted legacy dashboard and notice-management views into the classic administration area, retaining their original component hierarchy, layout, and responsive behavior where data and actions are supported.
- Connect the dashboard to Rhenium monitor overview, system-health, system-error-log, and operation-log operations. Show the real stuck-submission aggregate in the approved queue-card row and keep other legacy metric positions without contract-backed values empty.
- Connect notice listing, creation, editing, and deletion to the existing Rhenium notice API and its `notice:view` / `notice:manage` permission boundaries.
- Register the dashboard and notice pages in the single Rhenium router, PageId registry, access mapping, admin navigation, and breadcrumbs.
- Defer system configuration. The legacy sidebar points at `/admin/config`, but the legacy router has no mounted configuration view. This change adds no configuration route, page, or menu item.
- Make no backend, database, OpenAPI, generated-contract, or authorization changes.

## Capabilities

### New Capabilities

- `classic-admin-dashboard`: Classic administration dashboard and monitoring/audit presentation through the existing Rhenium contracts.
- `classic-admin-notice-management`: Classic notice-management workflow using the existing notice lifecycle API.

### Modified Capabilities

None. Existing monitor and notice API requirements remain unchanged.

## Impact

- Frontend PageIds, route registry, admin access/menu/breadcrumb, `features/admin/` operations and page state, classic dashboard and notice views, tests, and V08D acceptance documentation.
- Uses generated OpenAPI operations for `/api/admin/monitor/*` and `/api/admin/notices*`.
- The legacy dashboard's old API client is not migrated. The unmounted system-configuration destination is explicitly deferred.
