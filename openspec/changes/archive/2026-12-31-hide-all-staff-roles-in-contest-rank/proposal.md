# Proposal

## Why

When `hide_admin_in_rank` is enabled, the scoreboard currently hides sysadmins, contest creators, and collaborators, but users with other enabled staff roles can still appear. This change aligns the scoreboard with the approved rule that every user holding an enabled non-`user` role is hidden.

## What Changes

- Expand the rank exclusion set to include every user with an enabled role whose code is not `user`, while preserving creator and contest-collaborator exclusions.
- Preserve hidden staff omission from First Blood attribution and preserve the existing scope of admin contest statistics.
- Specify that disabled roles do not cause rank exclusion and that users with both `user` and an enabled non-user role remain hidden.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `contest-rank-and-clarifications`: define the full enabled non-user role exclusion behavior when `hide_admin_in_rank` is true.

## Impact

- Backend rank loading in `rhenium-contest` and its PostgreSQL-backed integration coverage.
- Existing `GET /api/contests/{id}/rank` behavior and the `contest-rank-and-clarifications` specification.
- No frontend, API shape, database schema, or admin statistics changes are in scope.
