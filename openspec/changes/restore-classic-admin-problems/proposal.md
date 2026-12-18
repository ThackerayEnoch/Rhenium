# Proposal

## Why

Classic administration needs the original problem authoring, testcase, tag and rejudge interfaces wired to the Rhenium services.

## What Changes

- Restore the original administration menu positions and six planned routes using the mounted legacy views and presentation dependencies.
- Connect authorized problem listing and authoring, statement uploads, checker compilation, testcase management, tag management and the four existing rejudge scopes.
- V08C contest management, V08D operations pages and V09 delivery remain separate.

## Capabilities

### New Capabilities

- `classic-admin-problems` covers the classic administrative problem, testcase, tag and rejudge workflows.

### Modified Capabilities

## Impact

Changes affect the frontend theme, routes and administrative feature modules. The server APIs, generated contracts, permissions, storage and judge execution policies remain governed by their existing specifications.
