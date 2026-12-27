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
The interface MUST allow authorized listing, creation, lifecycle changes, and role actions with confirmation for sensitive actions. The reset dialog MUST offer a separate on-demand reveal action. Spreadsheet import MUST provide a PrimeVue `DatePicker` and workbook modes (`RANDOM`, `OWNER_DEFAULT`, `CUSTOM_UNIFORM`) in the upload card. The account generator MUST retain its legacy three-column, three-mode layout, notice for default mode, and confirmed-only export.

#### Scenario: Bulk creation generates a random initial value for each row
- **WHEN** a permitted operator selects random mode and confirms a valid spreadsheet or account preview
- **THEN** the browser uses its secure random source to generate each initial value for submission, without exposing values in preview
- **AND** the successful response confirms the created identities for matching within the current result

#### Scenario: A user can view the permission catalog
- **WHEN** an authorized reader opens the permission catalog
- **THEN** the interface shows the real permissions and does not expose catalog mutations

#### Scenario: The bulk workflow prepares a uniform value
- **WHEN** a permitted operator chooses `CUSTOM_UNIFORM` or `OWNER_DEFAULT` on spreadsheet import, or `OWNER_DEFAULT` on the account generator
- **THEN** spreadsheet `CUSTOM_UNIFORM` masks the shared input, and `OWNER_DEFAULT` on BOTH spreadsheet import and generator submits only the fixed mode selection with forced first change and zero browser secret
- **AND** the generator exposes strictly `随机生成` / `默认密码` / `手动输入` (omitting `统一自定义`, clearing any prior uniform value on entry) and shows an empty disabled password box with an unambiguous non-secret notice in `默认密码` mode so operators never mistake notice text for the password
- **AND** the preview exposes mode, expiry and first-change status without credential text

#### Scenario: Per-row manual password mode validates rows without exposing credentials in preview
- **WHEN** a permitted operator chooses manual per-row mode in the 3-column batch generator (never exposed on spreadsheet import)
- **THEN** the parser pairs all columns strictly by original 1-based line number (handling CRLF, trailing newline, and middle blank lines while rejecting orphan/missing passwords and >500 rows with zero requests), stores passwords in an isolated transient map outside preview objects, forbids username renaming in manual preview, and clears credentials on submit, failure, unknown outcome, cancel, mode switch, route leave, or session change
- **AND** copy JSON and export Excel actions remain disabled until batch creation is confirmed and export only non-secret confirmed metadata isolated from random-mode credential export

#### Scenario: Admin selects server fixed initial password for confirmation during password reset
- **WHEN** an authorized admin clicks「设置为初始密码」in the reset-password dialog
- **THEN** the dialog enters a pending state indicating server-configured initial password reset with forced first change and sends zero network requests
- **AND** clicking「确认修改」sends `reset_password_mode = OWNER_DEFAULT` once, canceling or switching target clears the state, and `INITIAL_PASSWORD_MODE_UNAVAILABLE` fails safely without modifying the user

#### Scenario: Admin explicitly reveals and clears the default password
- **WHEN** an authorized admin clicks「查看默认密码」
- **THEN** the dialog requests `GET /api/admin/users/default-password` on demand and shows the returned value with hide and copy controls
- **AND** opening the dialog or choosing the reset mode never fetches the value
- **AND** hiding, closing, switching target, or unmounting immediately clears plaintext from the dialog state and DOM, including suppressing any reveal response still in flight
- **AND** the value stays out of browser storage and client logs, and an unsuccessful reveal displays no password

### Requirement: Audit and IP strategy pages use the existing scoped queries
The interface MUST expose login logs, online sessions (`nickname`, `online_admin_count`, severity-colored TTL progress bars), and full-width IP strategy management (single horizontal desktop toolbar with ~25-char `InputGroup`, status `Select`, create, refresh; compact 8-column table with version-checked inline view/edit/toggle/reset actions, no delete endpoint) through current permissions and paging. IP batches MUST present parsed results before submission.

#### Scenario: The IP strategy preview contains server errors
- **WHEN** batch parsing reports invalid rows
- **THEN** those rows display their validation errors and the operator can correct the input before confirming

#### Scenario: Listing, selecting and modifying strategies honor independent permissions
- **WHEN** a reader opens the page without write permission
- **THEN** the reader can page, filter via PrimeVue Select, and inspect saved policies via inline view controls across the full admin width without write controls
- **AND** at desktop widths the ~25-character search `InputGroup`, status `Select`, and available action buttons align on one horizontal row without clipping, wrapping cleanly on 390px viewports
- **AND** broad user search is enabled only with `user:view:all`
- **AND** a user with only `whitelist:manage` can reach the batch branch without the page firing read operations that require `whitelist:view`

#### Scenario: A previously unconfigured IP strategy was just created by another operator
- **WHEN** the page submits an explicit create-only write based on no saved strategy and receives a 409
- **THEN** it reloads the saved strategy and requires a fresh confirmation before any update

#### Scenario: Online users page displays nickname, global admin count, and TTL progress bar
- **WHEN** an authorized operator views `/admin/users/online`
- **THEN** the top cards show total online users and global `online_admin_count`, each row displays `nickname`, and the remaining-time column renders a clamped PrimeVue `ProgressBar` colored red (`<300s`), orange (`<900s`), or green (`>=900s`) based on `ttl_secs / token_ttl_secs`
- **AND** request failure renders a retry action distinct from the empty state

### Requirement: The administrative user list provides all existing display fields
Edit controls MUST follow `AdminUserDto.can_update`. Multi-select is limited to sysadmin (all enabled roles) and admin (target full-binding rank < 4, enabled choices rank ≤ 3). A teacher with `role:assign` may only toggle teacher for another eligible target with full-binding rank ≤ 2, preserving other roles or falling back to user when removing the sole teacher role. Pure problem editors MUST have no assignment entry point.

#### Scenario: A reader inspects a populated row at a narrow viewport
- **WHEN** a reader uses a 320-pixel or 375-pixel viewport or keyboard-only navigation to inspect a row with long values via the default PrimeVue「详情」button
- **THEN** the solid PrimeVue「详情」button allows a reader with `user:view:all` to inspect id, username, nickname, email, student number, avatar URL, school, major, real name, signature, initialization, disabled state, expiry, creation, update and last successful login timestamps, and each enabled role's name and code
- **AND** long values are readable without hover or page-wide horizontal scrolling and closing row details restores focus

#### Scenario: Edit and role-assignment buttons mirror backend hierarchy including disabled high-rank bindings and missing permissions
- **WHEN** a staff member views accounts with single or mixed roles
- **THEN** the edit, password reset, and account enable/disable entry points use the server's `can_update`, which reflects `user:update`, rank across all target bindings, and the pure problem editor/teacher edit restriction even when the opposing role is disabled
- **AND** a caller holding both problem editor and teacher is evaluated under the base hierarchy
- **AND** role controls require `role:assign` or sysadmin bypass and follow the separate assignment rules above

#### Scenario: The results contain missing values or the operator changes the search
- **WHEN** a reader changes a query via the ~25-character `InputGroup` search bar (aligned on the same desktop row as the create button) or inspects a record with absent profile values, avatar, roles, expiry or last successful login
- **THEN** the list preserves server search and pagination, resets search to the first page, and distinguishes empty results from loading or error
- **AND** missing values have explicit accessible labels and text state distinguishes disabled, expired and first-change flags

### Requirement: Bulk expiration defaults use local calendar time
Spreadsheet import and account generation MUST use PrimeVue `DatePicker` without verbose timezone strings in the main toolbar, validating raw manual input separately from the bound date model. Import MUST default to local midnight four calendar years later; generation MUST default to the next local day's same hour and minute with zero seconds. Confirmation MUST show the resolved local time and zone used to submit the UTC instant.

#### Scenario: Calendar arithmetic crosses a leap day or clock change
- **WHEN** the target month lacks the original date, or the default local time is ambiguous or missing
- **THEN** the day clamps to month end, repeated times choose the earlier occurrence, and missing default times advance to the first valid minute with a visible notice
- **AND** a nonexistent or malformed manually entered time (such as `2100/02/29` or a DST gap) requires correction and blocks preview/submission without falling back to a prior default, explicit clear allows `null` only on import (blocking generation), the main toolbar omits the `Asia/Shanghai (UTC+08:00)` summary string while the confirmation dialog shows the resolved local time and zone, and retrying the confirmed draft keeps its resolved instant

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

### Requirement: Classic notice administration requires notice management permission

The Classic admin notices route MUST require `notice:manage`. The Classic top navigation MUST show the administration entry only when the session can access at least one implemented administration route.

#### Scenario: An ordinary user opens the Classic site

- **WHEN** a signed-in user has no permissions granting access to an implemented administration route
- **THEN** the top navigation omits the administration entry and direct access to the notice administration route shows the forbidden surface

#### Scenario: A notice manager opens the Classic site

- **WHEN** a signed-in user has `notice:manage`
- **THEN** the notice management route is available and the user has an administration entry
