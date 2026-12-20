# Spec Delta

## ADDED Requirements

### Requirement: Classic contest problem selection prioritizes the title and preserves lineup state
The two Classic problem-selection dialogs MUST omit the difficulty column and prioritize title width. Where displayed, problem IDs, sequence and time, memory and stack controls MUST use compact columns with readable labels and values. Search, pagination, cross-page selection, ordering and blank-limit inheritance MUST remain available.

#### Scenario: Authorized editor selects and configures problems across pages
- **WHEN** an editor opens the lineup and picker dialogs, filters results and selects problems on multiple pages
- **THEN** both dialogs omit difficulty, titles receive the main text width, and numeric controls remain usable on desktop and narrow viewports
- **AND** selections and overrides persist, blank limits inherit original values, and the picker uses the public or administrative catalog only as permitted by the existing problem permission

#### Scenario: Reopening the problem picker starts from the current lineup
- **WHEN** an editor confirms an initial selection and later reopens the picker
- **THEN** the current lineup is preselected across searches and pages, and confirming another selection retains the order and limits of retained problems, appends new problems and applies explicit deselection
- **AND** dismissing the inner picker without confirming leaves the lineup unchanged

### Requirement: Classic contest form groups rank visibility and collaborators under advanced settings
The Classic contest create and edit forms MUST initially collapse「隐藏管理人员」and「协助用户」under advanced settings. The form MUST retain changes and hydrated values across collapse, and reveal relevant settings and feedback when an advanced operation fails.

#### Scenario: Authorized editor changes advanced values and saves while collapsed
- **WHEN** authorized staff edit the hide-admin flag or resolve and select collaborators and then collapse the section
- **THEN** their draft values are preserved and the appropriate existing create or edit operation receives the saved values
- **AND** reopening the form shows the confirmed values and opening an existing contest leaves the advanced section initially collapsed

#### Scenario: Non-core staff and advanced errors receive the appropriate controls
- **WHEN** a roster-only collaborator opens edit, or a core editor's collaborator update is rejected
- **THEN** roster-only staff still see only permitted roster actions, or the core editor sees the advanced error while retaining the draft and confirmation of any earlier successful edits
