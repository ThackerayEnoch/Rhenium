# contest-problems-and-collab Delta Specification

## MODIFIED Requirements

### Requirement: Classic contest form groups rank visibility and collaborators under advanced settings
The Classic contest create, copy, and edit forms MUST initially collapse「隐藏管理人员」,「开放测试点判题详情」(`open_case_result`, defaulting to `false` on fresh create and hydrated on edit/copy), and「协助用户」under advanced settings for `canEditCore` editors. The form MUST retain changes across collapse, submit `open_case_result` only on net local edits (preserving the latest server value otherwise alongside unmanaged `code_share`), and reveal feedback on failure.

#### Scenario: Authorized editor changes advanced values and saves while collapsed
- **WHEN** authorized staff open a fresh create form (where `open_case_result` defaults to `false`), expand advanced settings, toggle `hide_admin_in_rank` or `open_case_result` or resolve and select collaborators, and then collapse the section before saving
- **THEN** their draft values are preserved across collapse and `POST /api/admin/contests` receives the saved values (including `open_case_result: true` when enabled, or `open_case_result: false` when left untouched)
- **AND** reopening the form for an existing contest leaves advanced settings initially collapsed while hydrating the confirmed `hide_admin_in_rank`, `open_case_result`, and collaborator values

#### Scenario: Edit form preserves concurrent open_case_result flips unless explicitly changed
- **WHEN** a core editor loads an existing contest (`open_case_result = true`, later flipped on the server to `false`; or loaded `false`, later flipped on the server to `true`) and edits only another core field (such as title) without a net change to `open_case_result` (untouched or toggled then reverted) before saving
- **THEN** `PUT /api/admin/contests/{id}` sends the latest server `open_case_result` returned by the pre-update read (and preserves `latest.code_share`), syncs the form switch, `detail`, and baseline after confirmation so expanding advanced settings shows that latest value and a second Save sends no redundant core `PUT`
- **AND** when the editor explicitly makes a net change to `open_case_result` (e.g. `false` → `true` alone), `PUT /api/admin/contests/{id}` sends the editor's value while preserving `latest.code_share`, retains the draft without advancing baselines on failure, and skips core `PUT` altogether on roster-only saves with unchanged core fields

#### Scenario: Copy form hydrates source open_case_result and allows overriding before create
- **WHEN** staff with `contest:create` copy an existing contest whose `open_case_result` is `true`
- **THEN** advanced settings remain initially collapsed with `open_case_result` hydrated to `true`, and saving sends `true` (or `false` if staff toggle it off before saving) in `POST /api/admin/contests`

#### Scenario: Non-core staff and advanced errors receive the appropriate controls
- **WHEN** a roster-only collaborator (`canManage && !canEditCore`) opens edit, or a core editor's collaborator update is rejected
- **THEN** roster-only staff never see advanced settings (including `open_case_result`) and still see only permitted roster actions, or the core editor sees the advanced error while retaining the draft and confirmation of any earlier successful edits
