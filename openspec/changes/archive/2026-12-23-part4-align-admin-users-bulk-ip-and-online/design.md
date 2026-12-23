# Design: Part 4 — Admin User List/Details, Initial Password Helper, Bulk Import/Generator, IP Whitelist & Online Users

## 1. Backend Enhancements & Contract Sync (Block 4A)

### 1.1 Server-Side Fixed Initial Password Reset (`PUT /api/admin/users/{id}`, Item 20 / `e1055`)
- **`backend/crates/rhenium-user/src/admin/{dto.rs, service.rs, mod.rs}`**:
  - Add `#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)] #[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum ResetPasswordMode { OwnerDefault }` and `pub reset_password_mode: Option<ResetPasswordMode>` on `AdminUpdateUserRequest`.
  - Pass `fixed: Option<Extension<import::FixedInitialPassword>>` into `admin::update_user` (same injection as `admin::import_users`).
  - Validation BEFORE any DB write or session revocation:
    - If BOTH `request.reset_password.is_some()` AND `request.reset_password_mode.is_some()`, return `400 ErrorCode::ValidationFailed` ("不能同时指定自定义密码和固定初始密码模式").
    - If `request.reset_password_mode == Some(ResetPasswordMode::OwnerDefault)`: resolve `FixedInitialPassword` through the active `PasswordPolicyConfig`; if unconfigured or failing policy, return `400 ErrorCode::InitialPasswordModeUnavailable` ("固定初始密码模式不可用") without mutating DB, revoking sessions, or revealing the configuration.
  - Atomic transaction behavior (preserving existing `user:update` permission, hierarchy protection forbidding non-`sysadmin` from modifying `admin`/`sysadmin`, and `FOR UPDATE` lock):
    - When resetting via `OwnerDefault`: store Argon2id hash of the server-configured value, set `password_initialized = FALSE` AND **`must_change_initial_password = TRUE`** (enforcing the existing `user-auth-lifecycle` restricted first-change session where `roles`/`perms` stay empty until password change).
    - When resetting via explicit custom `reset_password`: store Argon2id hash, set `password_initialized = FALSE` and `must_change_initial_password = FALSE`.
    - In both reset paths: immediately revoke active sessions (`enqueue_session_revocations` + `try_complete_session_revocation`), invalidate `RedisKey::UserProfile(id)`, record `operation_log` without any credential text, and return `AdminUserDto` (zero password echo).

### 1.2 Explicit Per-Row Manual Mode for Batch User Creation (`MANUAL_PER_ROW`, Item 22 / Q5)
- **`backend/crates/rhenium-user/src/admin/{dto.rs, import.rs}`**:
  - Add `ManualPerRow` variant (`#[serde(rename_all = "SCREAMING_SNAKE_CASE")]` → `"MANUAL_PER_ROW"`) to `InitialPasswordMode`.
  - In `BatchPasswords::validate`:
    - `Some(InitialPasswordMode::ManualPerRow)` MUST require `request.initial_password.is_none()` (otherwise return `400 ValidationFailed`).
    - Validate EVERY item in `request.items`: `item.password` MUST be `Some(value)` (missing/blank returns `400 ValidationFailed` — never silently falls back to server generation), and `validate_password(value, policy)` MUST succeed (rejecting reserved values like `"reset"` and weak passwords without echoing any credential in errors, logs, or audit records).
  - In `BatchPasswords::for_row`:
    - `(Self::Manual, Some(value))` returns `Ok((value, None))` — stores Argon2id hash, returns `generated_password: None` (zero plaintext returned in HTTP response), and honors effective `need_change_password` (defaulting to `true`).
  - Existing modes (`None` legacy, `OWNER_DEFAULT`, `CUSTOM_UNIFORM`, `RANDOM_ALPHANUMERIC_10`) keep exact existing behavior.

### 1.3 Enriched Online Users Endpoint with Consistent Snapshot (`GET /api/admin/online-users`, Item 24)
- **`backend/crates/rhenium-auth/src/session.rs`**:
  - Add helper `pub fn is_privileged_online_session(roles: &[String]) -> bool`: returns `roles.iter().any(|code| !code.eq_ignore_ascii_case("user"))` (counts `sysadmin`, `admin`, `problem_editor`, `teacher`, `collaborator`, and any non-`user` custom role, matching legacy `roleId !== Role.STUDENT`).
  - Add `pub fn token_ttl_secs(&self) -> i64 { self.config.token_ttl_secs as i64 }` on `SessionStore` (guaranteed `>= 1` by `SessionConfig::validate`).
  - Extend `OnlineSessionPage` with `pub online_admin_count: u64` and `pub token_ttl_secs: i64`:
    - **Single Consistent Valid Set (Zero `KEYS *`, Atomic Snapshot TTL, Strict Chunk Completeness)**:
      - In `Backend::Redis`:
        1. Execute ONE atomic Lua script (`LUA_SNAPSHOT_ONLINE_INDEX`): `ZREMRANGEBYSCORE OnlineTokenIndex -inf now`, `n = ZUNIONSTORE <snap_key> 1 OnlineTokenIndex`, and if `n > 0` immediately `EXPIRE <snap_key> 10` (else `DEL <snap_key>`), returning `n`. Because creation and TTL are atomic, async cancellation can NEVER leave a persistent TTL-less snapshot copy. When `n == 0`, return empty `OnlineSessionPage { items: [], total: 0, online_admin_count: 0, token_ttl_secs }` immediately.
        2. Iterate `<snap_key>` from `offset = 0` while `offset < n` in `CHUNK = 256` steps: let `expected = (n - offset).min(256)` and read `entries = ZREVRANGE <snap_key> offset (offset + expected - 1) WITHSCORES`.
        3. **Fail-Closed Completeness Guard**: If `entries.len() != expected` (snapshot expired or disappeared mid-scan), NEVER treat the truncated scan as complete; delete `<snap_key>`, discard partial state, and allow at most 1 bounded retry (max 2 total attempts); if still incomplete, return `AppError::internal` (never partial `200`).
        4. For each complete chunk, run `MGET` on `LoginToken(token)` keys and filter out vanished (`None`) and corrupt JSON entries into one `valid` vector. Always `DEL <snap_key>` on normal and error exit (with 10s TTL fallback on task cancellation).
        5. **Explicit Snapshot Consistency Contract**: The frozen `<snap_key>` prevents concurrent renewals/logouts on `OnlineTokenIndex` from shifting offsets, duplicating tokens, or skipping renewed entries across chunks. Each token's `LoginToken` liveness is evaluated when its chunk's `MGET` executes: a session revoked *before* its chunk is read is excluded from all fields; a session revoked *after* its chunk was read remains included consistently across all fields of that response. Separate HTTP requests (`page=1`, `page=2`) create independent snapshots and do not share a cross-request point-in-time.
        6. Compute ALL response fields from the single filtered `valid` vector: `total = valid.len() as u64`, `online_admin_count = valid.iter().filter(|e| is_privileged_online_session(&e.session.roles)).count() as u64`, and slice `items = valid.into_iter().skip(page.offset as usize).take(page.limit as usize).collect()`.
      - In `Backend::InMemory`: build the exact same filtered non-expired `valid` vector, compute `total`, `online_admin_count`, `items` slice, and `token_ttl_secs` identically.
- **`backend/crates/rhenium-user/src/security/{dto.rs, service.rs, mod.rs}`**:
  - Add `pub nickname: String` to `OnlineUserDto`.
  - Add `OnlineUsersPageDto` (backward-compatible superset of `PageData<OnlineUserDto>`):
    ```rust
    #[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
    pub struct OnlineUsersPageDto {
        pub items: Vec<OnlineUserDto>,
        pub total: i64,
        pub page: u32,
        pub page_size: u32,
        pub total_pages: u32,
        pub online_admin_count: i64,
        pub token_ttl_secs: i64,
    }
    ```
  - Pass `State(pool): State<PgPool>` into `security::list_online_users` (already available in `routes<S>()`):
    - When `result.items` is non-empty, run ONE batch query `SELECT id, nickname FROM user_account WHERE id = ANY($1)` for the sliced page's distinct `user_id`s (zero N+1 queries; zero DB queries when page is empty), populating `nickname` from the map with graceful fallback to `entry.session.username` if a row is absent.
  - Register `OnlineUsersPageDto` and `ResetPasswordMode` in `backend/apps/rhenium-api/src/openapi.rs` and run `make sync-contracts && make verify-contracts` (path count stays `96`, operation count stays `117`).

---

## 2. Admin User List Search, PrimeVue Details & Initial Password Helper (Items 19–20 / `e1055`)

- **`frontend/src/themes/classic/pages/admin/user/UserList.vue`**:
  - **Search Bar (Item 19)**: Replace the separate `<InputText>` + plain text `<Button>` with PrimeVue `<InputGroup class="w-full sm:w-72">` combining `<InputText v-model="content" placeholder="输入关键词" aria-label="用户关键词" />` and `<Button type="submit" icon="pi pi-search" aria-label="搜索用户" />`. Keep Enter submission, page-1 reset, and distinct loading/error-retry/empty states.
  - **Reset Password Server-Default Helper (Item 20 / `e1055`)**:
    - **Zero Secret in Browser**: Frontend source, build bundle, requests, responses, logs, and screenshots MUST contain ZERO shared initial password values or reversible encodings (no Base64).
    - In the reset-password `<Dialog>` footer, keep `取消` on the left and group `[设置为初始密码, 确认修改]` on the right (`flex flex-wrap items-center justify-between gap-2`).
    - Clicking `设置为初始密码` clears `newPassword.value` and switches local state to `resetMode = 'owner_default'`, displaying a clear non-secret pending state ("将重置为服务端配置的固定初始密码，用户首次登录须强制修改密码", with a button to switch back to custom password input) and issuing **ZERO network requests** until the admin clicks `确认修改`.
    - Clicking `确认修改` sends ONE `PUT /api/admin/users/{id}` with `{ reset_password_mode: 'OWNER_DEFAULT' }` (under `busy` lock); if the server returns `INITIAL_PASSWORD_MODE_UNAVAILABLE`, displays the safe error toast without mutating user state.
    - Clicking `取消`, closing the dialog, completing save, or switching target user immediately resets `resetMode = 'custom'` and clears `newPassword.value = ''`.
    - Keep `UserList.vue <= 500` lines (currently 486 lines — extract the reset-password/role dialog or small helper if needed so every modified/new file stays strictly `<= 500` lines!).
- **`frontend/src/themes/classic/pages/admin/user/UserListRowDetails.vue` (Item 19)**:
  - Redesign inside PrimeVue `<Dialog>` using PrimeVue 4 components (`Avatar`, `Tag`, `Divider`, `Button`) + responsive TailwindCSS cards:
    - Top identity header: PrimeVue `<Avatar>` (rendering `safeAvatarUrl(user.avatar_url)` when loadable, falling back cleanly to initials/icon on missing or broken image, while still displaying the accessible `avatar_url` text / `无头像` / `头像不可用` label), `nickname`, `@username`, `ID`, and status `<Tag>`s (`启用`/`禁用`, `已初始化`/`待初始化`, `已过期`/`未过期`/`长期有效`).
    - Structured detail sections (账户与联系、学校与个人资料、时间与审计、角色 `<Tag>` list rendering `role.name（role.code）` or `无角色`).
    - Strictly preserve ALL 16+ `AdminUserDto` fields, `<time :datetime="...">`, timezone, explicit missing-value text (`未填写`, `无成功登录记录`, etc.), zero horizontal overflow at `320px`/`375px`, and focus restoration on close (`UserListRowDetails.test.ts` stays green and expanded).

---

## 3. Import Users & Batch Generator Legacy Alignment with Credential Safety (Items 21–22 / Q5)

- **PrimeVue Controls (`BulkUserSettings.vue` & `UserImport.vue`, Item 21)**:
  - Replace raw HTML `<select>`, `<input>`, `<button>` in `BulkUserSettings.vue` with PrimeVue 4 components (`Select`, `Password`/`InputText`, styled local date/datetime input preserving exact `bulkUserSettings.ts` DST/leap-day/invalid-local-time guarantees, `ToggleButton`, `Button`).
  - Integrate `BulkUserSettings` cleanly inside the `UserImport.vue` card header/settings panel (consistent card container, dark/light styling, no awkward unstyled bar floating outside `<FileUpload>`).
  - Keep `parseUserWorkbook` exact legacy rules (Sheet 1 Row 6+, Col B=`username`/`student_no`, C=`name`, D=`group`, `nickname = group + name`) + existing 5 MB / 500-row cap & missing-field validation.
- **Batch Account Generator (`UserGenerate.vue`, `userImport.ts`, `bulkUserSettings.ts`, `BulkUserResult.vue`, Item 22 / Q5)**:
  - Rebuild `UserGenerate.vue` with legacy 3-column input grid (`grid-cols-1 lg:grid-cols-3`):
    1. **用户名**: multiline `<Textarea>` (`每行一个用户名`).
    2. **密码设置**: header with PrimeVue `<Select>` supporting 4 modes — `随机生成` (`RANDOM_ALPHANUMERIC_10`, CSPRNG 10-char excluding `0Oo1Il`), `默认密码` (`OWNER_DEFAULT`, server fixed config), `统一自定义` (`CUSTOM_UNIFORM`, masked uniform password input), and `手动输入` (`MANUAL_PER_ROW`, per-line password `<Textarea>` enabled ONLY in `MANUAL_PER_ROW`).
    3. **昵称**: multiline `<Textarea>` (`每行对应昵称`).
  - Inline PrimeVue settings bar directly below the 3 columns: `过期时间` (defaulting to local same hour/minute next day per `classic-admin-users` spec, with `恢复默认到期` button and local timezone/DST adjustment notice) + `首次登录需要修改密码` PrimeVue `<ToggleButton>` (locked to `true` in `OWNER_DEFAULT`).
  - Results section (`生成结果 · 共 N 个账号`, capped at 1–500):
    - Toolbar actions: `复制JSON`, `导出数据`, `保存用户` (plus floating copy icon button inside the JSON panel).
    - Dual-pane layout: PrimeVue `<DataTable>` (`序号`, `用户名`, `昵称`) + formatted JSON `<pre>` preview.
  - **Strict Original-Line-Index Binding & Credential Safety (`classic-admin-users` Spec Compliance)**:
    - **Single-Pass Original-Line Pairing (`userGenerationDraft` / `parseGeneratorLines`)**:
      - Normalize `\r\n` → `\n` and strip at most one trailing EOF `\n` across all 3 inputs (`usernameInput`, `passwordInput`, `nicknameInput`), splitting into raw line arrays `uLines`, `pLines`, `nLines` (NOT filtering blank lines independently before zipping!).
      - Pair strictly by original 1-based line number `i + 1` up to the last non-blank line across all active columns:
        - If `uLines[i]` is blank AND `nLines[i]` is non-blank (or in `MANUAL_PER_ROW`, `pLines[i]` is non-blank): **REJECT** with line-specific error (orphan password/nickname on empty username line) and send ZERO requests!
        - If all active columns on line `i` are blank (middle empty line): skip line `i` cleanly without shifting line `i+1`'s password or nickname onto an earlier row.
        - In `MANUAL_PER_ROW`: if `uLines[i]` is non-blank and `pLines[i]` is blank → **REJECT** (missing password on line `i + 1`) and send ZERO requests!
        - If total paired rows `== 0` or `> 500` → **REJECT** and send ZERO requests!
    - **Isolated Transient Credential Map & Preview Integrity**:
      - Preview table and preview JSON NEVER include plaintext passwords (zero credentials in preview objects or DOM!).
      - Keep manual per-row passwords ONLY in a short-lived private `Map<number, string>` keyed by immutable preview row `id` inside `useUserImport()`, completely separate from preview row objects.
      - Preserve mandatory pre-submit confirmation preview dialog for ALL generator modes (`RANDOM_ALPHANUMERIC_10`, `OWNER_DEFAULT`, `CUSTOM_UNIFORM`, `MANUAL_PER_ROW`), and NEVER expose `MANUAL_PER_ROW` on the Excel workbook import entry (`entry === 'import'`).
      - In `MANUAL_PER_ROW` preview: **forbid editing `username` cells** (preventing a renamed account from inheriting another account's password); removing a preview row removes its entry by `row.id` without shifting remaining `row.id -> password` bindings; any mode change, cancel, submit completion, failure, unknown outcome, route leave, or session/permission change immediately clears the transient password map so failed/unknown credentials are NEVER reused.
    - **`复制JSON` and `导出数据` strictly operate on confirmed created results** (disabled before `保存用户` succeeds or when a submission fails/has unknown outcome, preventing unconfirmed/fake exports; enabled immediately upon confirmed success, delegating to `useBulkUserResult().deliver('json' | 'excel')` with server `/api/users/me` re-check, account-metadata-only payload, and Excel formula-injection text escaping!).
    - After `RANDOM_ALPHANUMERIC_10` save succeeds, `BulkUserResult` continues providing the double-confirmed `下载随机初始值 Excel` (5-min TTL, cleared immediately on download/expire/leave/permission loss; completely isolated from ordinary metadata export and unavailable for `MANUAL_PER_ROW` / `OWNER_DEFAULT` / `CUSTOM_UNIFORM`).

---

## 4. Full-Width IP Whitelist Legacy Alignment (`UserIPWhitelist.vue`, Item 23)

- **Layout & Toolbar**:
  - Remove `container mx-auto` cap (`w-full min-w-0 p-4`).
  - Unify into ONE responsive top toolbar (when `listActive`):
    - Keyword search (`InputGroup` with `<InputText>` + `<Button icon="pi pi-search" />`)
    - PrimeVue `<Select>` for status (`全部` / `启用` / `禁用` / `已过期`, replacing raw `<select>`)
    - Always-visible `新增IP规则` button (when `mayWrite`) — opens `UserIpStrategyEditor` in create mode with built-in target user picker (`AutoComplete` when `canSearch` / `user:view:all`, numeric user ID input otherwise) that checks the selected user's current strategy before save (`create_only: true` when unconfigured, `expected_updated_at` when existing!).
    - `刷新` button (`list.load()`).
  - Preserve `whitelist:manage`-only direct batch branch (`UserIPImportBatch`) without firing `whitelist:view` queries!
- **Compact 8-Column Table & Version-Checked Inline Row Actions**:
  - Remove the separate bottom "选定的用户规则" action strip; render 8 compact columns:
    1. `学号` (`username`)
    2. `昵称` (`nickname`)
    3. `IPv4策略` (desktop icon + severity `<Tag>` + CIDR count)
    4. `IPv6策略` (globe icon + severity `<Tag>` + CIDR count)
    5. `登录区域` (`<Tag>`)
    6. `过期时间` (expired highlighted in red; `永不过期` when null)
    7. `状态` (when `mayWrite`: PrimeVue `<ToggleButton>` bound to `data.is_enabled` that triggers version-checked confirmation without mutating optimistic state prematurely; read-only callers see status `<Tag>`)
    8. `操作` (inline icon buttons: `pi-eye` 查看详情; plus when `mayWrite`: `pi-pencil` 编辑, `pi-replay` 重置为放行 — zero hard-delete endpoint!).
  - **Stale-Read & Version Concurrency Guard (`ip.ts`)**:
    - Clicking inline `查看详情`, `编辑`, `状态切换`, or `重置为放行` fetches fresh `GET /api/admin/users/{id}/ip-strategy` guarded by monotonic `detailGen` + `targetUserId` before opening detail/editor or confirming write, preserving `expected_updated_at` (`409 IP_STRATEGY_VERSION_CONFLICT` reload + re-confirm) and `create_only: true` (`409` on concurrent first create).
    - Separate list error retry button (`list.error`) from empty state so failed list loads never display false empty messages.

---

## 5. Online Users Completeness (`OnlineUsers.vue`, Item 24)

- **`frontend/src/themes/classic/pages/admin/user/OnlineUsers.vue` & `frontend/src/features/admin/security.ts`**:
  - Top summary cards:
    - `当前在线人数`: `data?.total ?? 0` (or `—` while uninitialized/errored)
    - `在线管理员`: `data?.online_admin_count ?? 0` (global across all active sessions, replacing blank `&nbsp;`)
  - Table columns:
    - `昵称`: binds `slotProps.data.nickname` (now populated by backend `OnlineUserDto.nickname`)
    - `Token剩余时间`: displays formatted remaining duration with severity text class (`<300s` red, `<900s` orange, else green) AND PrimeVue `<ProgressBar :value="calculateProgress(slotProps.data.ttl_secs, tokenTtlSecs)" :showValue="false" style="height: 4px" :pt="{ value: { class: getTokenProgressClass(slotProps.data.ttl_secs) } }" />`, where `calculateProgress` clamps `Math.round((ttl / Math.max(1, tokenTtlSecs)) * 100)` into `[0, 100]`.
  - Keep distinct error retry button (`v-if="error"`) separated from empty state (`暂无在线用户`), and preserve `online:delete` kick confirmation.

---

## 6. Focused Real-Browser Visual & Interactive Acceptance (Block 4B)

- Separate from the 27 pre-existing E2E baseline failures, Block 4B runs a small targeted headless Chromium pass (script & artifacts in `/tmp/rhenium-block-4b-browser/`, zero repo pollution) at `390×844` and `1440×900` × Light & Dark themes (PLUS dedicated **`320×568` and `375×812`** narrow-viewport checks for `UserListRowDetails`) with deterministic fixture API routes:
  1. `/admin/users`: PrimeVue `InputGroup` search; dedicated **`320×568` and `375×812`** (plus `1440×900`) checks on PrimeVue-styled `UserListRowDetails` dialog verifying long fields, broken-avatar fallback, zero horizontal overflow, and keyboard `Escape` close restoring focus to invoking control; Reset Password `"设置为初始密码"` shows non-secret server-default confirmation state without sending `PUT` until `"确认修改"` (verifying zero shared password in bundle/requests/DOM/screenshots).
  2. `/admin/users/import` & `/admin/users/import?mode=generate`: PrimeVue controls inside import card (no `MANUAL_PER_ROW` option on import); 3-column generator with mode switching (`随机`/`默认`/`自定义`/`手动`), zero plaintext password in preview, `复制JSON`/`导出数据` disabled before confirmed save and enabled after save.
  3. `/admin/users/ip-strategies`: full-width layout (`scrollWidth <= clientWidth`), single toolbar with PrimeVue `Select` + always-visible `新增IP规则`, 8-column table with inline view/edit/toggle/reset.
  4. `/admin/users/online`: global `在线管理员` count, `nickname` column, and clamped severity-colored `<ProgressBar>`.
- If environment blocks headless Chromium, MUST mark explicitly as `NOT RUN / UNVERIFIED` with exact blocker and Owner manual verification checklist.
