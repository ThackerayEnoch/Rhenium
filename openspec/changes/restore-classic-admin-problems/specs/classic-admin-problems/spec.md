# Spec Delta

## Purpose

Restore classic administrative problem authoring, testcase and tag management, and submission rejudging through the existing Rhenium services.

## ADDED Requirements

### Requirement: Classic administration exposes authorized problem workflows
The classic administration shell SHALL expose registered problem, tag and rejudge views at their reviewed menu positions and apply the current route and resource access policies.

#### Scenario: Navigate from the problem list to an edit
- **WHEN** an authorized user opens an editable problem or its testcases from the problem list
- **THEN** the sidebar keeps the problem list highlighted and the breadcrumb identifies the destination.

#### Scenario: Resource access is denied
- **WHEN** a signed-in actor opens a protected route or requests a mutation outside the actor's authority
- **THEN** the app displays the authorized denial result and does not show a successful mutation.

### Requirement: Administrators can list and author problems
The classic problem views SHALL support server paging and filters, statement authoring, image uploads, language and tag selection, examples, and the existing judge configuration.

#### Scenario: Filter a problem list or change visibility
- **WHEN** an authorized user filters by ownership, keyword, visibility, tag or judge mode
- **THEN** the list shows the corresponding server results and total.
- **WHEN** the user confirms a visibility change
- **THEN** the saved visibility reflects the server outcome and the submitted snapshot preserves all other fields.

#### Scenario: Default new-problem languages and preserve existing selections
- **WHEN** an authorized author opens the create form and the enabled language catalog has loaded
- **THEN** the form starts with all currently enabled languages selected.
- **WHEN** an editor opens an existing problem
- **THEN** the form uses the saved language IDs.
- **AND** the statement toolbar leaves saving to the form's save control.

#### Scenario: Author a special or interactive checker
- **WHEN** an editor with compile permission submits valid checker code and a supported language for compilation
- **THEN** the editor shows the server compilation result for that exact code, mode and language.
- **WHEN** the editor is allowed to create a problem but lacks compile permission
- **THEN** the editor can submit the problem for the existing server-side validation.

### Requirement: Administrators can manage testcases with explicit file operations
The testcase view SHALL expose preview, inline edits, side-specific replacement and download, ZIP import and export, and confirmed deletion using the existing endpoints.

#### Scenario: Preview a truncated testcase
- **WHEN** the server reports a truncated side
- **THEN** the truncated value is read-only and full download or file replacement is available.

#### Scenario: A bulk deletion partially fails
- **WHEN** a confirmed selection contains one or more cases that fail to delete
- **THEN** the page refreshes from the server and retains failed cases still present.
- **AND** an unconfirmed result stops further deletion until the selection can be reconciled with the server.

#### Scenario: Import an archive
- **WHEN** a user chooses ZIP import
- **THEN** append is the default and replace requires explicit confirmation.

### Requirement: Administrators can manage tags
The tag view SHALL allow authorized administrators to search, create, edit and remove tags, including the existing description and enabled fields.

#### Scenario: Remove a tag
- **WHEN** an administrator confirms deletion
- **THEN** the view updates from the server result and exposes failure when deletion is rejected.

### Requirement: Administrators can confirm and inspect rejudge dispatch
The classic rejudge view SHALL support the submission, problem, contest and contest-problem scopes and display the response's total and failed dispatch counts.

#### Scenario: Confirm a problem rejudge
- **WHEN** an authorized administrator selects a problem and confirms the scope
- **THEN** the request defaults to practice submissions.
- **AND** contest submissions are included only after separately opting in with the applicable permission.

#### Scenario: Dispatch only partly succeeds
- **WHEN** the server reports failures after rejudge dispatch
- **THEN** the result distinguishes affected submissions and failed dispatches and does not offer an automatic whole-batch replay.
