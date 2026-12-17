# Proposal

## Why

The current Rhenium frontend is React, while the approved direction is to discard React and rebuild the first `classic` theme with Vue, using the old Distributed OnlineJudge Vue application as a reference. The existing migration plan, progress records, and standards assume React and therefore must be reconciled before implementation so the replacement preserves supported Rhenium behavior without importing obsolete APIs or permissions.

## What Changes

- **BREAKING (internal architecture):** Replace the React frontend with a Vue application; remove React-specific runtime, router, UI, test, and build integrations as their Vue equivalents are adopted.
- Keep the frontend rooted at `/`; do not add compatibility for legacy system paths or old bookmarks.
- Use PrimeVue as the primary UI component library. Keep the existing pnpm/Vite+ toolchain and generated OpenAPI contract unless V00 verifies a concrete incompatibility.
- Re-baseline the old Vue application's routes, views, nested components, workflows, roles, assets, and API calls against Rhenium's current OpenAPI, backend route assembly, requirements baseline, and authorization specs.
- Deliver the rebuild incrementally by business workflow. Layout and information presentation may change to improve usability, but supported data, actions, authorization, and outcomes must follow Rhenium contracts.
- Do not implement unsupported legacy API behavior or silently simulate success. Track such functionality as an API gap or an explicit product exclusion.
- This is an implementation-architecture replacement; it does not intentionally change observable Rhenium business behavior or public API contracts. OpenSpec behavior deltas are therefore skipped.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. Existing API and business behavior remain governed by their current specifications; this change replaces the frontend implementation framework only.

## Impact

- `frontend/`: Vite entry/configuration, React components and dependencies, routing, state/query integration, API clients, tests, e2e, and generated-contract consumers.
- `frontend/docs/` and `docs/standards/frontend.md`: migration plan, progress, framework guidance, and Vue/PrimeVue verification practices.
- `openspec/config.yaml`: project context should no longer describe the frontend as React-only.
- No intended Rust API, database migration, OpenAPI schema, or authorization behavior changes. Any discovered requirement for such changes is out of scope for frontend-only implementation and must be proposed and reviewed separately.
