# classic-admin-users Specification

## Purpose

Expose Rhenium account administration and audit services through the classic administration interface.

## Requirements

### Requirement: The classic administration shell presents authorized routes

The classic administration entry MUST link to an implemented page available to the current session. The sidebar and breadcrumb MUST follow implemented routes and use the existing session and backend authority.

#### Scenario: A guest opens a registered administration page
- **WHEN** a guest opens a registered administration path
- **THEN** login retains the requested destination
- **AND** a signed-in user without the required read or creation permission sees the forbidden surface

### Requirement: Administrative account actions respect existing authorization and credentials

The interface MUST allow authorized listing, creation, lifecycle changes and role actions using current contracts. Sensitive actions require confirmation and show server results. Spreadsheet import and account generation MUST share the same three initialization modes and review the batch before submission.

#### Scenario: Bulk creation generates a random initial value for each row

- **WHEN** a permitted operator selects random mode and confirms a valid spreadsheet or account preview
- **THEN** the browser uses its secure random source to generate each initial value for submission, without exposing values in preview
- **AND** the successful response confirms the created identities for matching within the current result

#### Scenario: A user can view the permission catalog

- **WHEN** an authorized reader opens the permission catalog
- **THEN** the interface shows the real permissions and does not expose catalog mutations

#### Scenario: The bulk workflow prepares a uniform value

- **WHEN** a permitted operator chooses custom-uniform or the approved Owner-default mode
- **THEN** the custom form masks the shared input or the browser submits only the fixed mode selection
- **AND** the preview exposes mode, expiry and first-change status without credential text

### Requirement: Audit and IP strategy pages use the existing scoped queries

The interface MUST expose login logs, online sessions and per-user IP strategy through current permissions and paging. IP strategy readers MUST be able to page through saved policies, filter by keyword and status, and select a row to view detail. IP batches MUST present parsed results before submission.

#### Scenario: The IP strategy preview contains server errors

- **WHEN** batch parsing reports invalid rows
- **THEN** those rows display their validation errors and the operator can correct the input before confirming

#### Scenario: Listing, selecting and modifying strategies honor independent permissions

- **WHEN** a reader opens the page without write permission
- **THEN** the reader can page, filter and inspect saved policies without write controls
- **AND** broad user search is enabled only with `user:view:all`
- **AND** a user with only `whitelist:manage` can reach the batch branch without the page firing read operations that require `whitelist:view`

#### Scenario: A previously unconfigured IP strategy was just created by another operator

- **WHEN** the page submits an explicit create-only write based on no saved strategy and receives a 409
- **THEN** it reloads the saved strategy and requires a fresh confirmation before any update

### Requirement: The administrative user list provides all existing display fields

The list or row detail MUST make every existing `AdminUserDto` display field available to `user:view:all` readers while preserving current server search and pagination and independent mutation guards.

#### Scenario: A reader inspects a populated row at a narrow viewport

- **WHEN** a reader uses a 320-pixel or 375-pixel viewport or keyboard-only navigation to inspect a row with long values
- **THEN** the reader can inspect id, username, nickname, email, student number, avatar URL, school, major, real name, signature, initialization, disabled state, expiry, creation, update and last successful login timestamps, and each role's name and code
- **AND** long values are readable without hover or page-wide horizontal scrolling and closing row details restores focus

#### Scenario: The results contain missing values or the operator changes the search

- **WHEN** a reader changes a query or inspects a record with absent profile values, avatar, roles, expiry or last successful login
- **THEN** search resets to the first server page and distinguishes empty results from loading or error
- **AND** missing values have explicit accessible labels and text state distinguishes disabled, expired and first-change flags

### Requirement: Bulk expiration defaults use local calendar time

Spreadsheet import MUST default to local midnight on the date four calendar years later. Account generation MUST default to the same local hour and minute on the next local day with seconds omitted. Confirmation MUST show the resolved local time and zone used to submit the UTC instant.

#### Scenario: Calendar arithmetic crosses a leap day or clock change

- **WHEN** the target month lacks the original date, or the default local time is ambiguous or missing
- **THEN** the day clamps to month end, repeated times choose the earlier occurrence, and missing default times advance to the first valid minute with a visible notice
- **AND** a nonexistent manually entered time requires correction, and retrying the confirmed draft keeps its resolved instant

### Requirement: Bulk results are transient and distinguish known outcomes

Ordinary Excel and JSON copy MUST contain only account metadata from confirmed successes. The authorized operator MUST explicitly confirm a separate Excel export of matched success rows from the current random batch. The interface MUST clear credentials when the short result window expires, after successful export, or upon leaving, replacing or losing the authorized result.

#### Scenario: A submission fails or the browser loses its response

- **WHEN** the server rejects the batch or the client cannot establish whether a submission committed
- **THEN** no success result, Excel download or copied JSON is available for that submission
- **AND** an ambiguous outcome is identified as unknown and the interface does not automatically submit again or infer that no account was created

#### Scenario: The operator copies or downloads a successful result

- **WHEN** the operator invokes Excel or JSON output from the current success panel
- **THEN** only the created account metadata is exported, formula-like data is written as text in Excel, and the result is unavailable after clearing the panel or losing the session

#### Scenario: An authorized operator exports the successful random rows

- **WHEN** the operator confirms sensitive Excel export a second time after a successful random batch
- **THEN** after checking current authority and matching confirmed account identities, the file contains only the successful usernames and their associated random initial values
- **AND** the confirmation explains that the file remains outside the application and the current plaintext result is cleared after download is initiated
- **AND** uniform credentials and preview, failed, unverifiable, expired or unknown results cannot be exported
