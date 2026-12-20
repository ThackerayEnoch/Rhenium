# Proposal

## Why

The legacy administration shell includes contest listing, creation/editing, and statistics pages, while the Rhenium frontend currently exposes contest participation without those administration views. Restoring these views now completes the next approved V08 administration slice using Rhenium's existing contest contracts and authorization model.

## What Changes

- Migrate the mounted legacy contest list, create/edit form, and statistics presentation into the classic administration area, preserving their structure, fields, and interactions where current contracts support them.
- Connect listing, paging, own/all scope, visibility, contest creation and updates, lineup/language selection, images, collaborators, participants, and statistics to existing Rhenium API operations.
- Preserve the original statistics card and per-problem table positions with real aggregate data. Batch 2 supersedes the empty time-series and per-student placeholders with the trend and separate restricted student read in `openspec/specs/contest-rank-and-clarifications/spec.md`.
- Remove the class-based participant selector because Rhenium has no group/class contract. Keep the participant-number entry and resolve it through the existing user-resolution contract.
- Do not add contest deletion, which has no API operation and is prohibited by the contest lifecycle specification. Batch 2 supersedes display of `creator_id` with the nickname and fallbacks in `openspec/specs/contest-lifecycle-and-access/spec.md`.
- Register Rhenium routes, PageIds, access checks, and administration navigation for this slice.

Out of scope are contest announcement administration, global notices, system settings, monitoring/audit pages, group/class management, and API or database changes.

## Capabilities

### New Capabilities

- `classic-admin-contests`: Observable classic administration behavior for listing, creating, editing, and viewing statistics for contests through existing Rhenium APIs.

### Modified Capabilities

None. Contest API behavior and authorization are already specified by existing contest lifecycle and contest collaboration capabilities.

## Impact

- Frontend routes, `PageId`, administration sidebar and breadcrumb, contest feature logic, classic administration pages, E2E tests, and V08 progress/acceptance records.
- Uses the existing generated OpenAPI contracts for `/api/admin/contests`, contest participants/collaborators, contest images, and contest statistics. Generated contracts and backend behavior remain unchanged.
