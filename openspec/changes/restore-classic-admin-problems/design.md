# Design

## Context

The user approved the V08B plan and five groups of adaptations. V08A provides the fixed administration sidebar, recursive menu, breadcrumb, independent scroll area and access-aware management entry. Register six PageIds in the same router and use the current session and generated API types.

## Goals / Non-Goals

- Directly migrate the mounted legacy templates, SCSS, utility classes and presentation dependencies. Keep application access in `app/`, request and form logic in `features/admin/`, and presentation in `themes/classic/`.
- Scope includes authorized reads and writes through existing contracts. Contest management, operation pages, and server changes belong to separate changes.

## Decisions

| Mounted source | Destination under `themes/classic/pages/admin/` | Approved wiring and presentation |
| --- | --- | --- |
| `AdminAside.vue:39–50,84–88` | Existing `layout/admin/` and MegaMenu | Restore problem management and rejudge at their original spots, using available leaves. Highlight the problem list for edit/testcases. Move category bindings to the editor tag section per G05. FPS and remote entries remain cut. |
| `ProblemList.vue:7–30,35–75,79–127` | `problem/ProblemList.vue` | A30 filters, total and 10-row pages. Place tag and mode after visibility. Reserve the removed remote action's space on desktop. Confirm visibility before fetching A33 and submitting a full snapshot. Resolve ownership from the server and preserve all other fields. Batch 2 supersedes the four blank author/time placeholders with the metadata and missing-value behavior in `openspec/specs/problem-catalog/spec.md`. |
| `ProblemCreate.vue`, `ProblemEditView.vue`, `ProblemEdit.vue:31–40,67–79,162–213,243–279,338–402` | `problem/` under the original filenames | Keep the shared Panel, four MdEditors, samples and CodeMirror dialogs. Leave difficulty and ACM/OI cells empty. Remove the extra source section, OI modes and remote branches. Put display ID after title and SPJ language inside the checker dialog. A30/A33 write, A31/A32 dry-run behind exact `problem:update`, A49 image, A72 languages, A81 tags, A46 creation under `tag:manage`. Use the safe existing Markdown preview. The user approved removing the inactive save control from each Markdown toolbar. Keep the form save button. Precheck all enabled A72 languages for new problems and retain saved language IDs during edit. |
| `ProblemTestCase.vue:6–29,38–63,75–116,188–209` | `problem/ProblemTestCase.vue` | Preserve score and subtask column slots. Use their old editor fields for sort order and enabled state. Replace the rename action with A39, with per-side A38 download and A35 export after refresh. A34/A37 handle small text and previews. A36 defaults to append and confirms replacement. Pair standalone files by stem and submit via A34 when inline-sized. Larger data uses ZIP. Sequentially delete via A37 and refresh remaining cases after a partial outcome. |
| `TagList.vue:23–61` | `problem/TagList.vue` | A46/A47, same responsive color tiles and confirmation. Add description and enabled after the original palette. Give edit, delete and color selection keyboard activation in place. |
| `RejudgeView.vue:4–65` | `judge/RejudgeView.vue` | Keep the three existing cards and append one for a problem scope. Use A01/A03 for authorized contest selectors, supplement titles via A66 where visible, and show the actual problem ID when no title is available. Confirm the chosen A40 scope. Show total and failed dispatch count. Including contest submissions in a problem rejudge requires explicit opt-in and `contest:update:all`. |

## Risks / Trade-offs

- A33 applies a complete update. Read the latest available detail immediately before an inline visibility write and use server ownership and lock results. There is no versioned write precondition in this contract.
- A37 preview is bounded and can be truncated. Omit untouched sides from partial writes and require a full replacement or download for truncated content. Use attachment downloads and existing request errors.
- Bulk testcase deletion and standalone pair creation are sequential single-item mutations. Report confirmed successes and failed or unconfirmed items. Refresh before repeating uncertain writes.
- Rejudge dispatch is separate from verdict completion. A partial result has no failed submission IDs, so the UI shows counts without replaying the full scope.

## Migration Plan

Migrate the sidebar entries and confirm their layout, then connect each legacy view against its current endpoint. Keep approved differences, sources, browser captures and limits in the V08B record. The frontend can be reverted independently of server deployment.
