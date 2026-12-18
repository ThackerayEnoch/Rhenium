## Why

Rhenium's classic frontend reaches the problem statement today. Restore the mounted legacy practice submission and judging views so a user can submit a solution, follow its verdict, and browse records using the current Rhenium service.

## What Changes

- Restore the legacy judging menu item in the existing MegaMenu and the practice actions, editor, and result dialogs in the problem view.
- Directly migrate the mounted legacy submission list and detail, with scoped adjustments for cursor paging and available metadata.
- Keep draft code, language, and undo history in tab memory. Use existing login return handling and typed submission and status endpoints.
- Verify equivalent old and new pages and preserve screenshots. Track the outstanding V04 restoration items in their existing change. Contest participation and subsequent batches remain separate.

## Capabilities

### New Capabilities

- `classic-submission-workflow` provides the classic practice editor, result tracking, and submission browsing.

### Modified Capabilities

None.

## Impact

The frontend gains two routes and a submission feature backed by existing generated contracts. Restore legacy CodeMirror and Prism presentation dependencies. Backend endpoints, permission semantics, database schema, and the judge execution chain are outside this change.
