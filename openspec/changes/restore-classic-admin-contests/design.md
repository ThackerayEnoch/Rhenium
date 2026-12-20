# Design

## Context

See `proposal.md` for motivation and `specs/classic-admin-contests/spec.md` for observable behavior. V08A supplies the shared administration shell and V08B supplies the existing PageId, route registry, menu, request, error, and access patterns. Contest administration contracts already exist in the generated OpenAPI schema. `ContestListItemDto` includes `creator_id`, `can_edit_core`, and `can_manage`; `AdminContestDetailDto` includes the editable contest configuration and collaborators. Create, core update, collaborator update, participant management, user resolution, contest image upload, and statistics use separate operations.

## Goals / Non-Goals

**Goals:**

- Preserve the mounted legacy list, create/edit and statistics view structure and PrimeVue/utility styling while replacing only route destinations, contract bindings and event wiring.
- Keep requests and business state in `frontend/src/features/admin/`, route and access registration in the app/theme registry boundary, and migrated display components in `frontend/src/themes/classic/`.
- Keep core contest editing, participant management, collaborator management and statistics visibility aligned with server-provided capabilities and existing permission specifications.

**Non-Goals:**

- Adding class/group endpoints or frontend group management.
- Adding new API operations, DTOs, migrations, delete behavior, or changes to contest authorization.
- Migrating contest announcement editing, global notices, system configuration, monitoring, audit pages, or class management.

## Decisions

### Routes and legacy views

Register Rhenium routes for the contest list, create form, edit form, and statistics view under `/admin/contests`. Keep the existing single router and PageId model. Place the contest-management section in the legacy administration menu position after problem management and before user management. Map old contest titles to `/contests/:contestId` and administration actions to the new Rhenium route names. After creation, return to the contest list so a create-only user is not routed to an edit page they cannot enter. Do not restore `/admin/homeworks` or other legacy URLs.

Migrate the mounted `HomeworkList.vue`, `HomeworkCreate.vue`, `HomeworkEdit.vue`, `HomeworkStatus.vue`, and the required presentation components from the read-only source. Preserve their DOM, class and style structure. Use the project's existing safe Markdown editor and PrimeVue components. Do not copy the legacy API module, DTOs, router, or authorization code.

### API and feature ownership

Add contest-administration operations beside existing `features/admin` code and use `apiClient`, `unwrap`, and generated `components`/`operations` types. Reuse the existing contest feature's read-only participation helpers only where their contract semantics match. Use `/api/admin/contests` for list/detail/create/update; existing participant, collaborator, resolver, image-upload and statistics endpoints for their separate operations; and existing admin problem/language reads for lineup choices. PrimeVue's existing Chart wrapper dynamically imports `chart.js/auto`, so include the Chart.js runtime dependency required to render the migrated contract-backed chart.

### Authorization and independently writable sections

Use the mounted read and write gates to determine administrative entry points, including the read-only `contest:view:all` permission. Use the fetched `can_edit_core` and `can_manage` fields as display capabilities. Core configuration and collaborator-list replacement require `can_edit_core`. Participant writes require `can_manage` and the mounted update permission gate. The statistics operation also accepts read-only global contest viewers. A collaborator who can manage participants but cannot edit core configuration sees the corresponding participant controls without editable core fields. The API remains authoritative for every operation, and authorization failures are surfaced and followed by a refresh where state may have changed.

### Separate core, collaborator and participant writes

Creation can send `collaborator_ids` and `participant_ids` with `CreateContestRequest`. Editing uses the core `SaveContestRequest`, then applies collaborator and participant changes through their dedicated operations. Load the current participant list before calculating additions/removals. Treat each write independently and report partial success. This follows the available API boundaries for separate writes. Batch 2 supersedes reloading the form on a later write failure with retained draft values and confirmed-step feedback. Roster retries read the current roster and send only remaining changes. See `openspec/specs/contest-lifecycle-and-access/spec.md` and the Batch 2 design.

### Participant resolution and missing class support

Replace the old class/group selector with the already-approved layout adaptation. Preserve the manual participant entry and resolution-result region, resolve usernames or student numbers with the current user-resolution endpoint, show unmatched values, and submit only selected matched user IDs. Do not synthesize group choices or class IDs.

### List visibility and creator data

Bind list paging, keyword, and own/all scope to the admin list query. Since no visibility-only update endpoint exists, fetch the current detail immediately before changing visibility and construct the full update request from that response. Refresh the row after success or failure. The API does not provide a version precondition, so the UI must not claim protection from a concurrent edit. Batch 2 supersedes display of `creator_id` with the nickname and fallbacks in `openspec/specs/contest-lifecycle-and-access/spec.md`.

### Approved form adaptations

- Keep the `HomeworkCreate.vue:128–152` MultiSelect and search header. Resolve the input by exact username or student number and keep selected users available between searches.
- Keep the two original lineup dialogs. Use a single-select for the `tag_id` filter at `HomeworkCreate.vue:310–312`. Add time, memory and stack limit columns before Operations in the selected lineup at `HomeworkCreate.vue:237–298`. An empty override inherits the problem limit. Batch 2 supersedes the empty difficulty cells and defines column widths for both dialogs in `openspec/specs/contest-problems-and-collab/spec.md`.
- Remove the inactive Markdown toolbar Save control at `HomeworkCreate.vue:15–18`. Keep the form's bottom Save button.
- Keep the original form field positions around `HomeworkCreate.vue:121–153` except where Batch 2 moves rank visibility and collaborator controls to the initially collapsed advanced section. Preserve the returned `code_share` and `open_case_result` values when saving, using the server defaults for a new contest. See `openspec/specs/contest-problems-and-collab/spec.md`.

### Statistics presentation

Map the four legacy summary-card positions to `registered_count`, `active_submitter_count`, `total_submissions`, and `total_ac`. Bind the per-problem table and bar-chart data to the returned problem statistics. Remove the legacy nonfunctional table actions and do not reuse its hard-coded sample values. Batch 2 supersedes the empty time-series and per-student placeholders with the trend and separate restricted student read in `openspec/specs/contest-rank-and-clarifications/spec.md`.

## Risks / Trade-offs

- [Core update and roster writes are separate requests] → Report each operation result independently and preserve unsaved input on failure. Batch 2 supersedes form reload on an uncertain outcome with visible feedback and retained input. See `openspec/specs/contest-lifecycle-and-access/spec.md`.
- [Visibility update submits a current full contest snapshot without a version token] → Fetch detail immediately before submit, preserve every returned field, refresh after the request, and disclose that concurrent updates are not version-guarded.
- [Class selection is unavailable] → Keep the approved manual resolution path and visibly report unmatched identifiers before submission.
- [V08C initially had no data for two statistics regions] → Batch 2 supersedes the blank placeholders and defines availability and access in `openspec/specs/contest-rank-and-clarifications/spec.md`.

## Migration Plan

1. Add the feature spec, route/PageId entries, permission mappings and sidebar section.
2. Migrate and wire the contest list, then the create/edit form, then statistics.
3. Add focused unit and Playwright coverage for access scopes, create/edit, participant resolution, partial writes, statistics rendering, and legacy layout interactions.
4. Capture old/new Chrome screenshots under equal theme, role, data and viewports, including desktop, legacy breakpoint edges and phone width. Record unsupported regions and any differences.
5. Run frontend checks/tests/build and applicable root checks, contract verification, both OpenSpec validations, and inspect the final diff. No generated contract changes are expected.

Frontend rollback consists of reverting the V08C frontend and documentation changes. It requires no server or database rollback.
