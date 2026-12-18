## Purpose

Expose practice submission, judging progress, and readable submission records in the classic frontend using Rhenium's submission lifecycle.

## ADDED Requirements

### Requirement: Practice submission uses the classic editor and preserves work within a tab

The classic problem view MUST offer the legacy editor and submit action using the problem's supported languages. Draft code, selected language, and undo history MUST survive dialog closure and in-app navigation for the same account and problem. Logging out, changing accounts, or reloading the tab MUST discard the in-memory draft. A submit action MUST send at most one request while an equivalent request is in flight.

#### Scenario: A guest opens the editor
- **WHEN** an anonymous visitor selects the submit action on an accessible practice problem and signs in
- **THEN** the application returns to that problem and opens the editor

#### Scenario: A submit request fails or its outcome is unknown
- **WHEN** a submit request is rejected or its outcome cannot be determined
- **THEN** the application preserves the draft and shows the outcome available to the frontend
- **AND** an unknown outcome offers checking submission records without automatically sending another submission

### Requirement: Judging progress is driven by the submission returned by the service

After a successful submit, the classic result dialog MUST use the returned submission ID. Open result dialogs, visible pending list records, and pending details MUST use lightweight progress reads. The frontend MUST stop polling when no view needs updates, after a terminal result, or on access failure.

#### Scenario: The submission is queued and completes
- **WHEN** a visible result receives pending status with a known queue-ahead count and later reaches a terminal status
- **THEN** the dialog shows the real number ahead including zero, and stops polling at the terminal result
- **AND** an open detail refreshes its permitted content at the terminal transition

#### Scenario: Status lookup temporarily fails
- **WHEN** a progress lookup fails while the result dialog is open
- **THEN** the original progress area offers a retry that reads status without creating another submission

### Requirement: Classic submission records use cursor paging and server visibility

The classic list MUST page by server cursor and expose public submission records and an authenticated-only own-record filter. Detail links MUST use current Rhenium routes. The frontend MUST independently gate code, diagnostics, and test cases by the detail response's visibility flags and actual values.

#### Scenario: Cursor navigation and own-record filter
- **WHEN** a visitor pages through records or signs in after selecting the own-record filter
- **THEN** the table shows the actual row range, uses the supplied cursor for forward navigation, and applies the authenticated filter after sign-in

#### Scenario: Detail summary is readable but sensitive fields are unavailable
- **WHEN** detail access succeeds with one or more content visibility flags disabled
- **THEN** the classic summary remains visible and each gated field is omitted unless its own flag and value allow display
