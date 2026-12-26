# Proposal

## Why

Administrative rejudge rejects some historical contest submissions after a problem leaves the lineup and gives administrators little information about incomplete judge data. The default staff grants also need to match the approved responsibilities without allowing a teacher to rewrite other roles or a pure problem editor to update a teacher's account.

## What Changes

- Load judge metadata for historical contest submissions with the problem's default limits when the lineup binding is gone. Identify missing languages and problems without enabled testcases.
- Seed the approved six-role permission matrix and upgrade existing databases with precise cache and session invalidation.
- Let authorized teachers grant or revoke only teacher membership on eligible accounts. Enforce the approved problem editor and teacher restrictions on administrative account edits.
- Apply the expanded editor permissions to existing contest statistics and staff clarification flows. Keep contest presentation and account controls in the parallel classic frontend work.

## Capabilities

### Modified Capabilities

- `rbac-authorization` — default role grants, assignment scope, and authoritative checks.
- `user-admin-management` — account edit hierarchy and problem editor/teacher restrictions.
- `database-migrations` — idempotent upgrade and initialization parity.
- `judge-result-and-rejudge` — historical contest metadata and actionable validation errors.
- `classic-admin-users` — user edit and role assignment controls for the revised policy.
- `contest-rank-and-clarifications` — authorized staff statistics and unread clarification badges.

## Impact

Touches the PostgreSQL migrations and initialization files, the user and submission services, and classic administration consumers. Existing APIs provide the data for these changes. Judge isolation, deployment configuration, ranking formulas, and contest verdict aggregation are out of scope.

Level 3 scope and verification were approved by the owner in group messages `e83e89e5-295a-456a-9d43-bc9c6c9ba978` and `ac3262b2-ce17-44d6-b5a1-96ad2f44437d`.
