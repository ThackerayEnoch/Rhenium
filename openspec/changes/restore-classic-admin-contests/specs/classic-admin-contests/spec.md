# Spec Delta

## Purpose

Defines the observable classic administration experience for listing, creating, editing, and inspecting contest statistics while preserving Rhenium's existing API, permissions, and contest lifecycle behavior.

## ADDED Requirements

### Requirement: Authorized administrators can browse contests in the classic administration list
The classic administration SHALL provide a paginated contest list with the legacy column order, own/all scope, keyword search, and public contest links. Visibility changes SHALL use the current contest detail and update contracts and report rejected updates without presenting them as successful.

#### Scenario: Administrator searches and pages through contests
- **WHEN** an administrator selects a scope, enters a keyword, or changes the page
- **THEN** the list displays the matching API results and total, retains the legacy table structure, and links each contest to its Rhenium contest route

#### Scenario: Contest creator is displayed
- **WHEN** a contest row is rendered
- **THEN** its creator column shows the nickname or fallback defined by Batch 2, which supersedes this change's earlier `creator_id` display. See `openspec/specs/contest-lifecycle-and-access/spec.md`

#### Scenario: Contest visibility update is rejected
- **WHEN** an administrator requests a visibility change and the API rejects the update
- **THEN** the row retains the server-confirmed visibility and displays the operation error

### Requirement: Contest creation and core editing preserve the legacy form through existing contest contracts
The classic administration SHALL preserve the legacy contest form fields and lineup interactions where represented by Rhenium contracts, including title, safe Markdown description, schedule, access mode, visibility, language selection, problem lineup, per-problem limit overrides, and rank visibility. Writes SHALL preserve previously saved code sharing and testcase-result visibility settings. Core updates SHALL follow Rhenium's contest creator and `contest:update:all` authorization rules.

#### Scenario: Authorized creator creates a contest
- **WHEN** a user with `contest:create` submits valid contest configuration and lineup data
- **THEN** the frontend creates the contest with Rhenium's generated request contract and returns to the authorized contest administration list

#### Scenario: Creator or global contest administrator edits core configuration
- **WHEN** a user authorized by the server opens and saves a contest's core configuration
- **THEN** the frontend loads current detail, submits the generated update request, and reports the confirmed result

#### Scenario: Administrator picks problems and enters optional limits
- **WHEN** an administrator opens the problem picker and selects a tag
- **THEN** the picker sends one tag filter and preserves selections across pages
- **AND** empty time, memory and stack override fields inherit the original problem limits

#### Scenario: Administrator searches for a collaborator
- **WHEN** an administrator searches from the collaborator dropdown with a complete username or student number
- **THEN** the dropdown shows the matching users and retains previously selected collaborators

#### Scenario: User without core-edit authority opens an edit route
- **WHEN** a user lacks `contest:update:all` and is not the contest creator with `contest:update`
- **THEN** the frontend does not expose core-edit controls and handles the server authorization response without treating a local route check as authorization

### Requirement: Protected contest participants are selected through supported user resolution
The classic contest form SHALL resolve entered usernames or student numbers through the supported contest user-resolution operation and SHALL allow only resolved user identifiers to be submitted. It SHALL NOT offer class/group selection because no current class/group contract supplies those choices.

#### Scenario: Administrator resolves and selects participants
- **WHEN** an administrator resolves a list of usernames or student numbers
- **THEN** matched users are displayed for confirmation, unmatched values are reported, and only selected matched user IDs are sent to the contest participant operation

#### Scenario: Class selection is unavailable
- **WHEN** an administrator configures a protected or private contest
- **THEN** the legacy class/group selector and its own-class filter are absent while the supported participant-resolution area remains available

### Requirement: Contest statistics display contract-backed data
The classic statistics page SHALL render the legacy four-card summary and per-problem table using contest statistics returned by Rhenium. Batch 2 supersedes the blank time-series and student placeholders. Trend availability and the separate authorized student read SHALL follow `openspec/specs/contest-rank-and-clarifications/spec.md`.

#### Scenario: Statistics show returned aggregates and per-problem results
- **WHEN** authorized contest staff open contest statistics
- **THEN** the four summary cards and per-problem table show values derived from the contest statistics response

#### Scenario: Unavailable trend or student data uses the applicable fallback
- **WHEN** the backend does not support the trend or the separate student read, or the caller lacks student access
- **THEN** the page follows the availability and access rules in `openspec/specs/contest-rank-and-clarifications/spec.md` without displaying fabricated values or nonfunctional actions
