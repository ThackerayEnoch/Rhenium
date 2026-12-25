# classic-system-settings Specification

## Purpose

Define the Classic administration experience for editing site presentation, registration policy and global self-service feature controls.

## Requirements

### Requirement: Classic lists system settings according to configuration permissions
The Classic administration menu SHALL expose a single「功能设置」entry under「系统设置」while preserving `/admin/system-settings` and all four legacy group URLs (`/site`, `/banners`, `/registration`, `/features`) in a PrimeVue 4 Accordion. Reading SHALL require `system_config:view`; editing and saving SHALL require both `system_config:view` and `system_config:update`.

#### Scenario: A viewer opens the settings group
- **WHEN** a signed-in operator with only `system_config:view` opens「功能设置」or any legacy settings URL such as `/admin/system-settings/banners`
- **THEN** the Accordion renders all four groups in read-only form with the matching group panel auto-expanded
- **AND** save and Banner upload actions are unavailable

#### Scenario: A user has no view permission
- **WHEN** an anonymous or unauthorized browser opens a settings deep link
- **THEN** normal login or forbidden navigation applies and no settings data is rendered

#### Scenario: A write-only caller follows a settings deep link
- **WHEN** a signed-in caller holding only `system_config:update` opens a settings URL
- **THEN** the page denies access and does not display configuration or revisions

### Requirement: Classic edits and applies site presentation
Authorized editors SHALL edit site title, subtitle, and footer (up to 512 characters, supporting safe inline Markdown `[text](url)` links with live preview and zero `v-html`) and manage Banners via PrimeVue `FileUpload`. Public `site_name` SHALL synchronize across pages and `document.title`, and the home page SHALL render Banners via PrimeVue `Carousel` with navigation arrows disabled (`showNavigators = false`).

#### Scenario: An editor uploads a Banner and saves its reference
- **WHEN** an editor selects a valid site image via PrimeVue `FileUpload`, adds its URL to the unsaved list and saves the edited list
- **THEN** the new item appears only after configuration save, and it appears in the selected position
- **AND** Classic renders the Banner list via PrimeVue `Carousel` with zero previous/next navigator buttons (`showNavigators = false`), indicator dots when multiple valid banners exist, safe image and link targets, and fallback to the default welcome image if all images fail

#### Scenario: Footer renders safe inline Markdown links without raw HTML execution
- **WHEN** an editor saves `site.basic.footer` containing `Powered by [Rhenium](https://github.com/ThackerayEnoch/Rhenium)` or an unsafe link such as `[bad](javascript:alert(1))`
- **THEN** `SettingsBasics.vue` displays a live preview and `HomePage.vue` renders `Powered by ` as text and `Rhenium` as an `<a>` link with `rel="noopener noreferrer"` and `target="_blank"` (internal `/...` paths render as router links)
- **AND** unsafe schemes (`javascript:`, `data:`, protocol-relative `//`) or raw HTML tags are never executed or rendered via `v-html`, remaining safe literal text

#### Scenario: Presentation configuration is empty or unavailable
- **WHEN** site metadata is unavailable or the valid Banner list is empty
- **THEN** the affected regions use the existing site identity, footer or welcome image as applicable

### Requirement: Classic reports save results and recovers from concurrent edits
Each Accordion settings group SHALL save its own key with isolated per-group draft, busy, conflict, and repair state, report pending, success, validation, permission and conflict states, and preserve unsaved input across all panels on failure or sibling saves.

#### Scenario: Saving one Accordion panel preserves unsaved drafts in sibling panels
- **WHEN** an editor has unsaved edits in「首页 Banner」and saves「站点基础」or navigates to another legacy settings deep link
- **THEN**「站点基础」saves independently and「首页 Banner」retains its unsaved draft without being overwritten

#### Scenario: Another operator saves the group first
- **WHEN** an editor submits a stale revision for one group
- **THEN** that group preserves its draft, rereads the current row and revision through the management GET and shows the difference without discarding sibling panel drafts
- **AND** a new PUT is sent only after explicit confirmation using the reread revision

#### Scenario: Rereading after a conflict fails
- **WHEN** the current row cannot be reread after a 409
- **THEN** the group retains its draft and conflict state and makes no automatic write attempt

#### Scenario: Permission changes during editing
- **WHEN** a save is rejected for permission (`401`/`403`) or returns a receipt-only write confirmation (`kind = receipt`) while a sibling panel upload or save is in flight
- **THEN** the page invalidates the global authorization generation, clears protected settings state so late sibling responses cannot restore data, and announces either the permission denial or the saved-but-unreadable receipt confirmation without claiming generic failure or populating blank defaults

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
