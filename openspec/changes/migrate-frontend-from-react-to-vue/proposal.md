# Proposal

## Why

Rhenium now runs Vue and has implemented V01–V04. Restore the original Distributed OnlineJudge interface by migrating the mounted legacy views into `classic`, while using Rhenium's existing data, operations, routes, and authority.

## What Changes

- **BREAKING (internal architecture):** Replace the React frontend with a Vue application; remove React-specific runtime, router, UI, test, and build integrations as their Vue equivalents are adopted.
- Keep the frontend rooted at `/`; do not add compatibility for legacy system paths or old bookmarks.
- Use PrimeVue as the primary UI component library. Keep the existing pnpm/Vite+ toolchain and generated OpenAPI contract unless V00 verifies a concrete incompatibility.
- Re-baseline the old Vue application's routes, views, nested components, workflows, roles, assets, and API calls against Rhenium's current OpenAPI, backend route assembly, requirements baseline, and authorization specs.
- Migrate the mounted legacy Vue files, template structure, PrimeVue components and slots, styles, breakpoints, and assets. Rewire source imports, route targets, data bindings and events. Record observable exceptions by source location and get user confirmation on visual or interaction trade-offs before editing the affected area.
- Restore and compare the navigation and global shell first, then the 12 currently registered V01–V04 routes. Keep V05+ in the roadmap beyond this restoration pass.
- Capture new and old screenshots with equivalent data, viewport, theme and role. Verify interactions in both browsers and record any unavailable comparison.
- This is an implementation-architecture replacement; it does not intentionally change observable Rhenium business behavior or public API contracts. OpenSpec behavior deltas are therefore skipped.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. Existing specifications govern API and business behavior. The restoration is scoped to presentation and its connection to those behaviors.

## Impact

- `frontend/`: Vite entry/configuration, React components and dependencies, routing, state/query integration, API clients, tests, e2e, and generated-contract consumers.
- `frontend/docs/` and `docs/standards/frontend.md`: migration plan, progress, framework guidance, and Vue/PrimeVue verification practices.
- `openspec/config.yaml`: project context should no longer describe the frontend as React-only.
- No intended Rust API, database migration, OpenAPI schema, or authorization behavior changes. Any discovered requirement for such changes is out of scope for frontend-only implementation and must be proposed and reviewed separately.
