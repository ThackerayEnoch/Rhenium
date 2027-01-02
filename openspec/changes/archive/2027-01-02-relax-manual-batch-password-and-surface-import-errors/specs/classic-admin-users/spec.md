# classic-admin-users Delta Specification

## MODIFIED Requirements

### Requirement: Administrative account actions respect existing authorization and credentials
The interface MUST support authorized listing, creation, lifecycle/role actions with confirmation, and on-demand reset default password reveal. Spreadsheet import and the generator MUST use PrimeVue `DatePicker`, support up to 2,000 rows with full-batch internal duplicate and DB preflight checks, submit execution-bound 100-item chunks, preview random passwords with concise draft/confirmed Excel export confirmations in `RANDOM_ALPHANUMERIC_10`, and keep `OWNER_DEFAULT` credential-free.

#### Scenario: Account generator offers rule-based and paste-lines entry with a full-width live preview table
- **WHEN** an operator with `user:create` opens `/admin/users/import?mode=generate` or `/admin/users/import`
- **THEN** `/admin/users/import?mode=generate` opens directly into a streamlined theme-aligned PrimeVue + TailwindCSS workspace (no rule-based batch generation tab/form and no legacy half-screen raw JSON `<pre>` dump) with a top `账号策略设置` card co-locating `密码方式`, `过期时间`, and `首次登录需要修改密码` (defaulting to off/`false` in `RANDOM_ALPHANUMERIC_10` and `MANUAL_PER_ROW`, including on route switch into generate mode and after returning from `OWNER_DEFAULT`, while `/admin/users/import` keeps first-login password change enabled by default) above the `逐行粘贴账号` card and full-width live preview table
- **AND** `/admin/users/import` separates bulk policy settings (`BulkUserSettings`) into a dedicated card outside PrimeVue `FileUpload`'s `#header` toolbar so file controls and queue cards remain uncluttered across light, dark, and narrow viewports
- **AND** the generator exposes strictly `随机生成` (`RANDOM_ALPHANUMERIC_10`, default) / `默认密码` (`OWNER_DEFAULT`) / `手动输入` (`MANUAL_PER_ROW`), showing an unambiguous non-secret notice in `默认密码` mode

#### Scenario: Bulk creation generates a random initial value for each row
- **WHEN** a permitted operator enters rows in the account generator or parses one or more Excel workbooks (up to 2,000 merged rows) in `RANDOM_ALPHANUMERIC_10` mode
- **THEN** the browser immediately generates a 10-character cryptographic random password (`crypto.getRandomValues`, excluding `0/O/o/1/I/l`, containing at least one letter and one digit) bound in memory to each row and displays username, nickname, and initial password in the paginated preview table with visibility toggle, single-row regeneration, and batch regeneration
- **AND** before submission, the operator may run a clearly labeled draft (uncreated) Excel export after a concise confirmation stating that the accounts are not yet imported, contain plaintext passwords, and are saved locally outside the app; download executes only after live `cache: 'no-store'` `/api/users/me` recheck and post-await validation of actor, permission, and draft revision, with formula-like values neutralized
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
- **THEN** the parser pairs columns strictly by original 1-based line number (handling CRLF, trailing newline, and middle blank lines while rejecting orphan/missing passwords, >2,000 rows, control characters, passwords exceeding 128 Unicode characters, and case-insensitive trimmed `reset` with zero requests and without echoing any password text)
- **AND** the generator clearly indicates that manual passwords do not require strong password complexity, accepts simple non-empty passwords (such as short numeric or letter-only values), stores manual passwords in an isolated transient map outside non-secret metadata exports, masks manual password cells in preview, forbids username renaming while bound to manual rows, and clears credentials on submit completion, mode switch, route leave, session change, or `pagehide`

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

### Requirement: Bulk results are transient and distinguish known outcomes

Before creation, the client MUST flag full-batch internal duplicates (`username`, `email`, `student_no`) separately from DB preflight conflicts without an idle multi-chunk disclaimer. Up to 2,000 valid rows MUST run in locked 100-item chunks, surfacing backend 4xx error messages cleanly without leaking 5xx details, and separating confirmed, failed, unsubmitted, and unknown outcomes. Post-import exports MUST cover confirmed rows only.

#### Scenario: Full-batch internal duplicates and database conflicts block creation before any account is written
- **WHEN** a merged batch (including rows across workbooks or spanning chunk boundaries such as row 1 and row 101) contains duplicate normalized usernames, lowercased emails, or trimmed case-sensitive student numbers (ignoring empty optional values), or `POST /api/admin/users/import/check` reports existing database identifiers
- **THEN** the interface marks all participating internal-duplicate rows distinctly from database-existing conflict rows, blocks submission with zero `POST /api/admin/users/import` calls, and allows fixing or removing conflicts before retrying preflight
- **AND** `POST /api/admin/users/import/check` transmits only whitelisted identifier fields without passwords or profile fields

#### Scenario: Large valid batch submits sequentially in execution-bound 100-item chunks with live progress
- **WHEN** an operator confirms import of up to 2,000 valid non-conflicting rows (e.g., 250 rows across 100/100/50 chunks)
- **THEN** the idle preview omits the verbose pre-submit multi-chunk disclaimer paragraph while the client locks editing, regeneration, mode switching, and duplicate submission against an immutable run snapshot bound to actor, run revision, draft revision, and policy, re-validating session and `user:create` after preflight and before/after each chunk
- **AND** only identity-matched 201 responses promote chunk rows to confirmed created status with live progress updates

#### Scenario: A submission fails or the browser loses its response
- **WHEN** chunk `k` fails with a definite 4xx error (400/403/409/etc., excluding 408), an ambiguous error (5xx/408/network/mismatched 201), or the session is revoked, switched, or unloaded mid-flight
- **THEN** the client halts remaining chunks `k+1..M`, suppresses late responses on session invalidation or unload without claiming an in-flight chunk rolled back, and explicitly distinguishes confirmed rows (`1..k-1`), failed or unknown chunk `k`, and unsubmitted rows (`k+1..M`)
- **AND** for definite 4xx rejections on both `/admin/users/import?mode=generate` and `/admin/users/import`, the client displays the backend's 4xx error message (falling back to a safe error-code message when the response omits `message`) in both the toast notification and the halted alert banner instead of a generic retry message, while 5xx responses remain sanitized
- **AND** retry selects only definite failed and unsubmitted rows with a fresh full preflight check, never resending confirmed or unknown-outcome rows and never inferring ownership from preflight

#### Scenario: Preflight conflict check fails with a backend 4xx validation error
- **WHEN** `POST /api/admin/users/import/check` fails with a 4xx business/validation error either during manual conflict detection or during the preflight step of submission on `/admin/users/import?mode=generate` or `/admin/users/import`
- **THEN** the client surfaces the backend's 4xx error message (or safe error-code fallback when absent) in the toast notification without overwriting it with a generic retry message, while keeping 5xx errors sanitized and creating zero accounts

#### Scenario: The operator copies or downloads a successful result
- **WHEN** the operator invokes metadata Excel or JSON output from the confirmed result
- **THEN** only confirmed created account metadata is exported (excluding plaintext passwords), formula-like data is written as text in Excel, and the result is unavailable after clearing the panel or losing the session

#### Scenario: An authorized operator exports the successful random rows
- **WHEN** an authorized operator confirms sensitive Excel export from a completed or partially halted `RANDOM_ALPHANUMERIC_10` result
- **THEN** after a separate concise confirmation stating that only created accounts' plaintext passwords are included, the file is saved locally outside the app, and page records are cleared immediately upon download, a live `cache: 'no-store'` `/api/users/me` recheck verifying exact actor identity and `user:create`, and post-await validation of revision and the 5-minute TTL (starting at full completion or partial halt), the downloaded file contains only confirmed created rows matched to their submitted random passwords
- **AND** initiating confirmed sensitive download immediately clears transient plaintext credentials so they cannot be exported again, while revocation, actor switch, `pagehide`, draft edit, or TTL expiry blocks download and clears all plaintext from memory and DOM
- **AND** uniform/default/manual credentials and failed, unverified, unsubmitted, expired, or unknown-outcome rows are never exported as confirmed random credentials
