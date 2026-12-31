# Spec Delta

## MODIFIED Requirements

### Requirement: Administrative account actions respect existing authorization and credentials
The interface MUST support authorized listing, creation, lifecycle/role actions with confirmation, and on-demand reset default password reveal. Spreadsheet import and the generator MUST use PrimeVue `DatePicker`, support up to 2,000 rows with full-batch internal duplicate and DB preflight checks, submit execution-bound 100-item chunks, preview random passwords with draft/confirmed Excel export in `RANDOM_ALPHANUMERIC_10`, and keep `OWNER_DEFAULT` credential-free.

#### Scenario: Account generator offers rule-based and paste-lines entry with a full-width live preview table
- **WHEN** an operator with `user:create` opens `/admin/users/import?mode=generate` or `/admin/users/import`
- **THEN** `/admin/users/import?mode=generate` opens directly into a streamlined theme-aligned PrimeVue + TailwindCSS workspace (no rule-based batch generation tab/form and no legacy half-screen raw JSON `<pre>` dump) with a top `账号策略设置` card co-locating `密码方式`, `过期时间`, and `首次登录需要修改密码` above the `逐行粘贴账号` card (usernames and optional nicknames, adding a per-row password textarea only in `MANUAL_PER_ROW` mode) and full-width live preview table
- **AND** `/admin/users/import` separates bulk policy settings (`BulkUserSettings`) into a dedicated card outside PrimeVue `FileUpload`'s `#header` toolbar so file controls and queue cards remain uncluttered across light, dark, and narrow viewports
- **AND** the generator exposes strictly `随机生成` (`RANDOM_ALPHANUMERIC_10`, default) / `默认密码` (`OWNER_DEFAULT`) / `手动输入` (`MANUAL_PER_ROW`), showing an unambiguous non-secret notice in `默认密码` mode

#### Scenario: Bulk creation generates a random initial value for each row
- **WHEN** a permitted operator enters rows in the account generator or parses one or more Excel workbooks (up to 2,000 merged rows) in `RANDOM_ALPHANUMERIC_10` mode
- **THEN** the browser immediately generates a 10-character cryptographic random password (`crypto.getRandomValues`, excluding `0/O/o/1/I/l`, containing at least one letter and one digit) bound in memory to each row and displays username, nickname, and initial password in the paginated preview table with visibility toggle, single-row regeneration, and batch regeneration
- **AND** before submission, the operator may run a clearly labeled draft (uncreated) Excel export after confirming that accounts are not yet created and the file resides outside the app; download executes only after live `cache: 'no-store'` `/api/users/me` recheck and post-await validation of actor, permission, and draft revision, with formula-like values neutralized
- **AND** editing nicknames or adding/removing rows preserves existing rows' bound passwords; modifying ANY exported field (username, nickname, email, student_no, row set, password, expiry, or first-change flag) marks a prior draft export stale and prompts re-export; submitting sends the exact bound passwords without re-rolling
- **AND** transient plaintext passwords remain strictly in memory (never persisted to storage, URL, or console) and are cleared from state and DOM on mode switch, route leave, session/actor change, permission revocation, or `pagehide`, suppressing late async responses

#### Scenario: A user can view the permission catalog
- **WHEN** an authorized reader opens the permission catalog
- **THEN** the interface shows the real permissions and does not expose catalog mutations

#### Scenario: The bulk workflow prepares a uniform value
- **WHEN** a permitted operator chooses `CUSTOM_UNIFORM` or `OWNER_DEFAULT` on spreadsheet import, or `OWNER_DEFAULT` on the account generator
- **THEN** spreadsheet `CUSTOM_UNIFORM` masks the shared input, and `OWNER_DEFAULT` on both spreadsheet import and generator submits only the fixed mode selection with forced first change and never displays or exports the server default password
- **AND** the preview exposes mode, expiry, and first-change status without any server default credential text

#### Scenario: Per-row manual password mode validates rows without exposing credentials in preview
- **WHEN** a permitted operator chooses `MANUAL_PER_ROW` in the batch generator (never exposed on spreadsheet import)
- **THEN** the parser pairs columns strictly by original 1-based line number (handling CRLF, trailing newline, and middle blank lines while rejecting orphan/missing passwords and >2,000 rows with zero requests), stores manual passwords in an isolated transient map outside non-secret metadata exports, masks manual password cells in preview, forbids username renaming while bound to manual rows, and clears credentials on submit completion, mode switch, route leave, session change, or `pagehide`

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
