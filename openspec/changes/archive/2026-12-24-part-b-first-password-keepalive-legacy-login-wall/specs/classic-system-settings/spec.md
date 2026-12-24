## MODIFIED Requirements

### Requirement: Classic makes policy effects visible without losing work

Classic SHALL expose the `allow_legacy_login`（「允许通过旧系统登录」, defaulting to `false`）toggle inside the `auth.policy` Accordion panel alongside `allow_register` and `require_student_no`, hide disabled registration/legacy-login entry buttons on `LoginPage`, and name the disabled action at registration, profile, practice and contest submission, or feedback controls. Existing data and authorized recovery actions SHALL remain reachable.

#### Scenario: Administrator toggles allow_legacy_login and allow_register in system settings
- **WHEN** an authorized administrator toggles「允许通过旧系统登录」or「开放注册」in the `auth.policy` panel and saves with the current revision
- **THEN** Classic persists all three `auth.policy` booleans, refreshes registration policy state, and immediately reflects button visibility on `LoginPage` and closed state on `RegisterPage`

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
