## MODIFIED Requirements

### Requirement: The administrative user list provides all existing display fields
The user list MUST align its ~25-character PrimeVue `InputGroup` search bar and create button on one desktop row, style「详情」as a default solid PrimeVue `Button`, expose all `AdminUserDto` fields to `user:view:all` readers inside the detail dialog while preserving server search, pagination, and independent mutation guards, and mirror backend role hierarchy via `AdminUserDto.max_role_rank` on edit (`actorRank >= max_role_rank`) and role-assignment (`sysadmin`/`admin` only) controls.

#### Scenario: A reader inspects a populated row at a narrow viewport
- **WHEN** a reader uses a 320-pixel or 375-pixel viewport or keyboard-only navigation to inspect a row with long values via the default PrimeVue「详情」button
- **THEN** the reader can inspect id, username, nickname, email, student number, avatar URL, school, major, real name, signature, initialization, disabled state, expiry, creation, update and last successful login timestamps, and each role's name and code inside the PrimeVue-styled dialog
- **AND** long values are readable without hover or page-wide horizontal scrolling and closing row details restores focus

#### Scenario: Edit and role-assignment buttons mirror backend hierarchy including disabled high-rank bindings and missing permissions
- **WHEN** a `teacher` with `user:update`, an `admin` with `user:update` and `role:assign`, a `sysadmin`, or an operator lacking `user:update` / `role:assign` views rows spanning single roles, mixed roles, unknown roles (`max_role_rank = 0`), and targets combining an enabled low role with a disabled high-rank role (`max_role_rank` reflecting all bound roles)
- **THEN** edit controls appear iff the operator holds `user:update` and `actorRank >= row.max_role_rank` (hiding edit controls on disabled-high-rank targets even when only a lower enabled badge is visible)
- **AND** role-assignment controls appear iff the operator holds `role:assign`, can open `Roles`, and is `sysadmin` (all rows, all enabled roles) or `admin` (strictly rows with `row.max_role_rank < 4`, with `sysadmin` and `admin` excluded from selectable roles)

#### Scenario: The results contain missing values or the operator changes the search
- **WHEN** a reader changes a query via the ~25-character `InputGroup` search bar (aligned on the same desktop row as the create button) or inspects a record with absent profile values, avatar, roles, expiry or last successful login
- **THEN** search resets to the first server page and distinguishes empty results from loading or error
- **AND** missing values have explicit accessible labels and text state distinguishes disabled, expired and first-change flags
