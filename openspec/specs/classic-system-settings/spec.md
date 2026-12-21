# classic-system-settings Specification

## Purpose

Define the Classic administration experience for editing site presentation, registration policy and global self-service feature controls.

## Requirements

### Requirement: Classic lists system settings according to configuration permissions

The Classic administration menu SHALL expose site basics, home banners, registration and features under `/admin/system-settings`. These pages SHALL require `system_config:view`. Editing and saving SHALL require both `system_config:view` and `system_config:update`.

#### Scenario: A viewer opens the settings group
- **WHEN** a signed-in operator with only `system_config:view` opens the group or a settings deep link
- **THEN** the current setting and selected group are visible in read-only form
- **AND** save and Banner upload actions are unavailable

#### Scenario: A user has no view permission
- **WHEN** an anonymous or unauthorized browser opens a settings deep link
- **THEN** normal login or forbidden navigation applies and no settings data is rendered

#### Scenario: A write-only caller follows a settings deep link
- **WHEN** a signed-in caller holding only `system_config:update` opens a settings URL
- **THEN** the page denies access and does not display configuration or revisions

### Requirement: Classic edits and applies site presentation

Authorized editors SHALL be able to edit site title, subtitle and footer and to add, remove and reorder Banner references. Signed-in pages SHALL show available public site information and Banner items in saved order.

#### Scenario: An editor uploads a Banner and saves its reference
- **WHEN** an editor uploads a valid site image, adds its URL to the unsaved list and saves the edited list
- **THEN** the new item appears only after configuration save, and it appears in the selected position
- **AND** Classic presents safe image and link targets and supports keyboard selection of another item

#### Scenario: Presentation configuration is empty or unavailable
- **WHEN** site metadata is unavailable or the valid Banner list is empty
- **THEN** the affected regions use the existing site identity, footer or welcome image as applicable

### Requirement: Classic reports save results and recovers from concurrent edits

Each settings group SHALL save its own key, report pending, success, validation, permission and conflict states, and preserve unsaved input on failure.

#### Scenario: Another operator saves the group first
- **WHEN** an editor submits a stale revision
- **THEN** the page preserves the draft, rereads the current row and revision through the management GET and shows the difference
- **AND** a new PUT is sent only after explicit confirmation using the reread revision

#### Scenario: Rereading after a conflict fails
- **WHEN** the current row cannot be reread after a 409
- **THEN** the page retains the draft and conflict state and makes no automatic write attempt

#### Scenario: Permission changes during editing
- **WHEN** a save is rejected for permission
- **THEN** the page announces the failure without claiming success or silently resubmitting

### Requirement: Classic makes policy effects visible without losing work

Classic SHALL name the disabled action at registration, profile, practice and contest submission, or feedback controls. Existing data and authorized recovery actions SHALL remain reachable.

#### Scenario: Policy changes while a form is open
- **WHEN** a user's write is denied after policy closes
- **THEN** Classic displays the action-specific reason, refreshes policy and preserves editable input and existing results
- **AND** it never automatically retries the write

#### Scenario: Policy reopens
- **WHEN** Classic receives the reopened state
- **THEN** the corresponding action becomes available according to the user's existing permissions and the user can retry from the retained work

#### Scenario: A user navigates with a keyboard or a narrow viewport
- **WHEN** the user operates tab navigation, group links, toggles, save feedback and Banner controls in light or dark mode at 1440px or 390px widths
- **THEN** the active group, the focus target and the meaning of statuses remain readable without color, with no page-level horizontal overflow or keyboard trap
