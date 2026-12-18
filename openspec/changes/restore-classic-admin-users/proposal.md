# Proposal

## Why

V08A restores the legacy administration shell and user administration views against Rhenium's current account, authorization and audit services.

## What Changes

- Restore the classic administration entry, fixed sidebar, recursive navigation, breadcrumb and scrolling workspace.
- Connect account listing, creation, update, password reset, import, role assignment, role permissions, permission catalog, per-user IP strategies, online sessions and login logs.
- Leave problem administration, contests, notices, settings and monitoring to V08B–V08D.

## Capabilities

### New Capabilities

- `classic-admin-users` covers classic navigation and user administration through the existing authorized APIs.

### Modified Capabilities

## Impact

Frontend only. Retains the current router, session and API contracts, with a local spreadsheet reader for the reviewed spreadsheet import.
