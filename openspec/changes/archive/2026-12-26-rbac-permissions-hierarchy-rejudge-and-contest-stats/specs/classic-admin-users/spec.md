## MODIFIED Requirements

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
