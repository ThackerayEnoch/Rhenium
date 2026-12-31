# Design

## Context & Decisions

This Level 2 frontend-only change refines three UX details in the classic admin bulk user creation flow (`/admin/users/import?mode=generate` and shared preview/result components) per Owner instruction `c582143a-ee88-47c7-bade-e8e68008affd`, without altering any backend API, contract, or security boundary.

### 1. Account Generator Default First-Change (`UserImport.vue`)

- **Current behavior**: `UserImport.vue` initializes `const firstChange = ref(true)`, sets `firstChange.value = true` on `entry` change, and mutates `if (value === 'OWNER_DEFAULT') firstChange.value = true` on `mode` change.
- **Target behavior**:
  - Initialize `const firstChange = ref(!generating.value)` so:
    - `/admin/users/import?mode=generate` starts with `firstChange = false` (toggle displays `否`, `aria-pressed="false"`, preview displays `首次改密：无需`, submitted `need_change_password: false`).
    - `/admin/users/import` starts with `firstChange = true` (unchanged; `currentPolicy()` continues enforcing `firstChange: mode.value === 'OWNER_DEFAULT' || !generating.value || firstChange.value`).
  - In `watch(entry, ...)`: set `firstChange.value = !generating.value` so navigating from import to generate resets to `false`, and navigating from generate to import resets to `true`.
  - In `watch(mode, ...)`: remove `if (value === 'OWNER_DEFAULT') firstChange.value = true`. Because `BulkUserSettings.vue` already binds `:modelValue="mode === 'OWNER_DEFAULT' || firstChange"` with `:disabled="busy || mode === 'OWNER_DEFAULT'"` and `currentPolicy()` already evaluates `mode.value === 'OWNER_DEFAULT' || !generating.value || firstChange.value`:
    - Selecting `OWNER_DEFAULT` still locks the toggle ON (`true`) and submits `need_change_password: true`.
    - Switching back from `OWNER_DEFAULT` to `RANDOM_ALPHANUMERIC_10` or `MANUAL_PER_ROW` no longer gets stuck at `true`; it returns to the operator's non-default value (`false` by default).
    - Operators can still manually toggle `首次登录需要修改密码` ON/OFF in `RANDOM_ALPHANUMERIC_10` and `MANUAL_PER_ROW` modes, and toggling still marks prior draft exports stale (`draftRevision += 1`) and invalidates halted preview/result credentials as before.

### 2. Concise, Direct Export Confirmation Copy (`BulkUserPreview.vue` & `BulkUserResult.vue`)

Both `UserGenerate` and `UserImport` render the shared `BulkUserPreview.vue` (pre-import draft export dialog) and `BulkUserResult.vue` (post-import confirmed random-password export confirmation). Updating the shared copy keeps both surfaces consistent without duplicating divergent confirmation wording while preserving every normative security disclosure in `classic-admin-users`.

| Surface | Before | After |
| --- | --- | --- |
| Draft export dialog header (`BulkUserPreview.vue`) | `导出待导入草稿 Excel（未创建）` | `导出草稿 Excel（未创建）` |
| Draft export dialog body (`BulkUserPreview.vue`) | `当前列表中的 {{ users.length }} 个账号尚未导入系统（未创建草稿）。导出的 Excel 文件包含明文随机初始密码且保存在应用之外、无法撤回，请通过受限渠道保管并在后续修改列表或策略后重新导出。` | `当前 {{ users.length }} 个账号尚未导入系统。导出文件含明文密码并保存在本地，请妥善保管。` |
| Draft export dialog buttons (`BulkUserPreview.vue`) | `取消导出` / `确认导出草稿 Excel` | `取消` / `确认导出` |
| Confirmed random export dialog header (`BulkUserResult.vue` inline) | `下载已创建账号随机初始值 Excel` | `下载随机密码 Excel` |
| Confirmed random export body (`BulkUserResult.vue` inline & modal) | `下载文件仅包含已确认创建账号的可读取随机初始值。文件保存在应用之外且无法撤回，下载启动后内存中的敏感凭据将立即清除，请通过受限渠道交付并及时清理副本。` (and modal variant) | `仅含已创建账号的明文密码。文件保存在本地，下载后将立即清除页面记录，请妥善保管。` |
| Confirmed random export buttons (`BulkUserResult.vue` inline & modal) | `取消下载` / `确认下载随机初始值` | `取消` / `确认下载` |

- **Preserved runtime safeguards**: Live `cache: 'no-store'` `/api/users/me` recheck, post-await actor/permission/revision/TTL validation, formula neutralization, stale-draft alert banner, single-use confirmed download clearing, and `pagehide`/revocation wiping remain completely unchanged.

### 3. Removal of Idle Multi-Chunk Description (`BulkUserPreview.vue`)

- Remove the idle `role="note"` block (`v-if="users.length > importChunkSize && runState.phase === 'idle'"`) in `BulkUserPreview.vue` that displayed:
  > 当前共 {{ users.length }} 名用户，将按每片 {{ importChunkSize }} 人顺序分 {{ totalChunks }} 片提交。提交前会先执行全量冲突预检；自第 101 行起跨分片无法整批回滚，若中途失败或超时将立即停止后续分片。
- Because `BulkUserPreview.vue` is shared across both `UserGenerate` and `UserImport`, removing this block removes that sentence consistently on both pages.
- **Preserved runtime safeguards**: Full-batch `POST /api/admin/users/import/check` preflight, 100-item sequential chunk execution (`importChunkSize = 100`), submit button label (`确认分片导入（N 人）`), active chunk progress bar, and halted partial-failure/unknown status badges and retry controls remain completely unchanged.

## Risks & Mitigations

- **Risk 1: Shared copy scope between `UserGenerate` and `UserImport`**.
  - Owner asked to keep import's first-change default unchanged (`导入用户不变`), asked to shorten the generator's export modal copy (`生成用户界面，导出按钮弹窗写的太啰唆了，简洁点直白点`), and pasted the exact multi-chunk sentence to delete.
  - Mitigation: First-change default is strictly isolated to `generate` (`import` stays `true`). For the shared `BulkUserPreview` / `BulkUserResult` components, applying the concise export confirmation copy and removing the idle multi-chunk sentence avoids duplicated copy branches and is explicitly surfaced to the Owner for confirmation during Level 2 pre-implementation review.
- **Risk 2: Switching to `OWNER_DEFAULT` and back in `UserGenerate` could accidentally stick `firstChange` to `true`**.
  - Mitigation: Remove the `firstChange.value = true` side effect from `watch(mode)` and add an explicit Vitest regression assertion covering initial `false` → `OWNER_DEFAULT` (`true`, disabled) → back to `RANDOM_ALPHANUMERIC_10` / `MANUAL_PER_ROW` (`false`, enabled) and verifying `need_change_password: false` in the submitted payload.
- **Risk 3: Shortened confirmation copy dropping security disclosures**.
  - Mitigation: Both shortened messages explicitly state account creation status (`尚未导入系统` / `仅含已创建账号`), plaintext password content (`含明文密码`), external local file storage (`保存在本地`), and immediate post-download clearing for confirmed exports (`下载后将立即清除页面记录`).

## Rollback Plan

Pure frontend change across 3 Vue files and 2 Vitest test files. Reverting the commit restores the prior default (`firstChange = true`), verbose dialog copy, and idle multi-chunk note with zero backend or data impact.
