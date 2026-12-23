## MODIFIED Requirements

### Requirement: Classic navigation bar and problem detail present ordered metadata, author, and closable 30s statistics
`AppTopBar.vue` MUST place「排行榜」after「反馈」and before「管理」, suppress `<MegaMenu>` arrow-key nav switching, display user avatars with `pi-user` fallback, structure the account dropdown header, and link「安全设置」to `/users/{id}?tab=security`. `ProblemStatement.vue` MUST omit testcase mode and stack-limit tags, render `题目ID / 时间限制 / 空间限制 / 判题模式 / 类型: ACM` (`warn` yellow), show `出题人`, and render a closable 30s 6-verdict card.

#### Scenario: Classic problem detail orders metadata tags, shows author, and toggles 30s statistics polling
- **WHEN** a user opens a practice or contest problem detail page in Classic UI
- **THEN** the metadata row omits testcase mode and stack-limit tags and renders `题目ID`, `时间限制`, `空间限制`, `判题模式`, and `类型: ACM` (styled with PrimeVue `severity="warn"` yellow) in order, and the top-right card displays `出题人` (`creator_nickname || creator_username || '—'`)
- **AND** the right sidebar displays the 6-verdict statistics card (without problem title) below tags polling every 30s; clicking close hides the card and stops polling, reopening resumes polling, and route switch or unmount clears timers and discards stale responses

#### Scenario: Classic top navigation bar positions Ranklist after Feedback and before Admin
- **WHEN** `AppTopBar.vue` renders navigation items for an authenticated user
- **THEN** the item order is `首页`, `题目`, `评测`, `比赛`, `反馈`, `排行榜`, followed by `管理` (when authorized)
- **AND** clicking a navigation item and pressing `ArrowLeft` or `ArrowRight` does not move topbar menu focus or switch pages while page scrolling remains unaffected

#### Scenario: Classic topbar renders user avatar with fallback and links Security to profile tab
- **WHEN** an authenticated user with a valid avatar, a broken avatar URL, or no avatar opens the topbar account menu
- **THEN** the topbar trigger renders the avatar image when valid and falls back cleanly to `pi-user` when missing or broken, the dropdown displays a structured account header, and clicking「安全设置」navigates to `/users/{id}?tab=security`
