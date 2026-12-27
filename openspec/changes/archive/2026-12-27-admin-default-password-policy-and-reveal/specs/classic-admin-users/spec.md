## MODIFIED Requirements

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
