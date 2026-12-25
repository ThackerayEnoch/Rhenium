# Design: Polish Submissions Filter, Contest Form Crash, Aura Error/Submit/Carousel Views, Monitor Resolve/Nickname, Footer Links, RBAC Hierarchy & Fixed Password Compose Wiring (Items 5–14)

## 1. Submission List `problem_id` Filtering & Filter Bar (Item 5)

### 1.1 Backend Verification & Regression Coverage
- Verify `GET /api/submissions` (`SubmissionListQuery` + `rhenium-submission/src/query/list.rs`) with both Axum query extraction unit tests and isolated PostgreSQL integration tests:
  - Filtering by `problem_id=2521` returns ONLY rows with `s.problem_id = 2521` (never rows from other problems) while preserving `id DESC` cursor pagination, `mine=true`, `contest_id`, `status`, and practice/hidden-problem visibility rules.
  - Non-positive or non-numeric `problem_id` returns HTTP 400.
  - If any root cause is discovered during reproduction (e.g., query extraction, visibility predicate, or parameter binding), fix it directly in `rhenium-submission/src/query/`.

### 1.2 Frontend `positiveId`, `catalog.ts` & `StatusIndex.vue` Filter UI
- Harden `positiveId` in `frontend/src/features/submissions/progress.ts` so it accepts trimmed positive integer strings (`"2521"`), safe positive integer numbers (`2521`), and single-element arrays (`["2521"]`) from Vue Router query values, returning `undefined` for invalid/empty/zero/negative inputs.
- In `frontend/src/features/submissions/catalog.ts`, expose `problemId = computed(() => positiveId(route.query.problem_id))` and `setProblemId(value: number | undefined)` (updating `route.query.problem_id` and clearing `cursor`, preserving `mine` and other valid filters). Ensure `listSubmissions` always forwards `problem_id: problemId.value` and cursor pagination (`goFirst`/`goPrevious`/`goNext`) retains `problem_id`.
- In `frontend/src/themes/classic/pages/submissions/StatusIndex.vue`:
  - Remove unused legacy `filterDisplay="menu"` / `:showFilterMatchModes="false"` attributes that had no bound `:filters` model.
  - Add a clean PrimeVue Aura + TailwindCSS filter toolbar in the `#header` slot (only on practice `/submissions` when `contestId === undefined`):
    - Compact `InputGroup` (`InputText` numeric problem ID filter with submit button & Enter-to-apply);
    - Active filter `Tag` (e.g., `题目 #2521` with clickable clear icon button) when `problemId` is active so operators immediately see and can clear the filter;
    - Existing「只显示自己」`ToggleSwitch` and refresh `Button`.

## 2. Contest Form Crash Fixes & PrimeVue Aura Error / Code Submit Redesign (Items 6, 7, 8)

### 2.1 Contest Form Dangling Reference Fixes (Item 6)
- `frontend/src/themes/classic/pages/admin/contest/ContestLineupDialog.vue`: remove the dangling `lineupError.value = ''` in `watch(visible)` left over from commit `4027a33`.
- `frontend/src/themes/classic/pages/admin/contest/ContestForm.vue`: restore `createdId` in the destructuring of `useAdminContestForm(contestId, copyFrom)` so `saveAndReturn()` does not throw `ReferenceError: createdId is not defined` after creating a contest.
- Add component tests in `ContestForm.test.ts` proving clicking「点击编辑比赛题目」opens `ContestLineupDialog` without throwing or triggering `ErrorState`, and creating a contest navigates cleanly to `AdminContests`.

### 2.2 ErrorState Page Redesign (Item 7)
- Redesign `frontend/src/shared/ErrorState.vue` with PrimeVue Aura + TailwindCSS (`Card`, `Button`, `Tag`, PrimeIcons):
  - Centered responsive surface card (`mx-auto my-8 w-full max-w-lg`) with `role="alert"`, clean semantic Aura surface/border tokens (`border-surface-200 dark:border-surface-800 bg-surface-0 dark:bg-surface-900 shadow-sm`), circular danger/warn icon badge (`pi pi-exclamation-triangle`), exact heading「页面暂时无法显示」, exact guidance「请返回首页后重试。如果问题持续，请联系管理员。」, and clear button row: primary「返回首页」(`pi pi-home`) + secondary outlined「刷新页面」(`pi pi-refresh`, calling an optional `reload` prop defaulting to `() => window.location.reload()`).
  - Keeps compact visual rhythm whether rendered inside full `AppLayout` / `AdminLayout` or embedded inside `HomePage` notice failure state, preserving full Light & Dark mode contrast.
  - Because `App.test.ts:152` is a pre-existing baseline failure that remains out of scope (and MUST NOT be weakened), add an independent passing component test suite `frontend/src/shared/ErrorState.test.ts` verifying: (a) returning home from a non-home route resets `appError` and navigates to `/`; (b) returning home when already on the home route resets `appError` cleanly; and (c) clicking「刷新页面」invokes the reload handler.

### 2.3 Problem Code Submission Modal Redesign (Item 8)
- Redesign the code submission `<Dialog>` in `frontend/src/themes/classic/pages/problems/ProblemSubmission.vue` using PrimeVue Aura + TailwindCSS:
  - Replace deprecated `primevue/dropdown` (`Dropdown`) with PrimeVue 4 `primevue/select` (`Select`).
  - Spacious responsive modal (`:style="{ width: '58rem', maxWidth: '94vw' }"`, `:draggable="false"`, `modal`) with custom `#header` displaying a PrimeIcon code badge,「代码提交」title, and optional problem tag (`题目 #{{ problem.id }}`).
  - Structured top control bar (`flex flex-wrap items-center justify-between gap-3 rounded-lg border border-surface-200 dark:border-surface-700 bg-surface-50 dark:bg-surface-800/60 px-3.5 py-2.5`):
    - Left: `<label for="submission-language">编程语言</label>` + PrimeVue `Select` (`filter`, `:filter-fields="['label', 'name']"` as a Vue dynamic array binding so filtering by language name works, `w-56`);
    - Right: live code metrics (`N 行 · X B / 64 KiB` using UTF-8 byte count, highlighted in red when `> 65536`) + subtle secondary text `Button`「清空代码」(disabled when empty or submitting).
  - Framed CodeMirror container (`overflow-hidden rounded-lg border border-surface-200 dark:border-surface-700`) with `:tab-size="4"` (fixing the `:tab-size="40"` typo), responsive min/max height (`min-h-[380px] max-h-[55vh] overflow-y-auto`), preserving `@ready="restoreEditor"` and `@change="rememberEditor"` draft history.
  - Clean footer bar separated by a subtle top border with Cancel (`severity="secondary" text`) and primary Submit (`icon="pi pi-send"`, `label="提交代码"`) buttons, preserving `policyFailed` retry, `submissionBlocked`/`policyPending` disable gates, and the existing judge status modal intact. Verify `:filter-fields` filtering by language name in `ProblemSubmission.test.ts`.

## 3. Dashboard Error Resolution & Operation Actor Nickname (Item 9)

### 3.1 Backend `OperationLogDto.nickname`
- `backend/crates/rhenium-monitor/src/operation_logs/dto.rs`: add `pub nickname: Option<String>` to `OperationLogDto`.
- `backend/crates/rhenium-monitor/src/operation_logs/service.rs`: update `SELECT` to include `u.nickname` from the existing `LEFT JOIN user_account u ON u.id = ol.user_id`.
- Sync `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`.
- Keep existing `PATCH /api/admin/monitor/errors/{id}/resolve` (`monitor_resolve_error`, requiring `monitor:manage` at middleware + in-tx check, updating `is_resolved` and recording `operation_log` atomically).

### 3.2 Frontend Resolve Action, Stale-Read Race Protection & Nickname Display
- `frontend/src/features/admin/monitorApi.ts`: add `resolveMonitorError(id: number, isResolved: boolean, client: ApiClient = apiClient)` calling `PATCH /api/admin/monitor/errors/{id}/resolve` with `{ is_resolved: isResolved }`.
- `frontend/src/features/admin/monitorResource.ts` & `frontend/src/features/admin/monitor.ts`:
  - `useMonitorResource` stores `data` in a `shallowRef` and skips `load()` when `loading.value === true`; therefore:
    - Never mutate `data.value` items in place; always perform **immutable replacement** (`errors.data.value = { ...current, items: current.items.map(...) }`, `errorDetail.data.value = { ...detail, is_resolved: isResolved }`) so `shallowRef` reliably notifies subscribers.
    - Track a dashboard lifecycle generation (`sessionGen`, incremented inside `clear()`, which fires on actor/permission change, 401/403 denial, and `onScopeDispose`) alongside `resolvingErrorIds = ref<Record<number, boolean>>({})` (cleared inside `clear()`).
    - Add a forced-refresh helper (reusing `resource.reset(true); return resource.load();`) that **invalidates any in-flight older GET generation** (so a delayed pre-PATCH GET cannot overwrite post-PATCH state) and immediately starts a new-generation GET even if a previous GET was still `loading`.
  - Implement `setErrorResolved(id: number, isResolved: boolean)`:
    - Rejects/no-ops if `denied.value || !canManage.value || resolvingErrorIds.value[id]` (per-ID single-flight lock; double-clicking the same ID sends strictly 1 PATCH).
    - Captures `const opGen = sessionGen` before `await resolveMonitorError(id, isResolved, client)` and releases `resolvingErrorIds` in `finally` (guarded by `opGen === sessionGen`).
    - On success:
      - If `opGen !== sessionGen || denied.value || !canManage.value || !mounted`, discard silently (no backfill after permission loss, actor switch, or unmount).
      - Immutably replace the matching entry in `errors.data.value` (if loaded) and immutably replace `errorDetail.data.value` **only if** `diagnostic.value === id && errorDetail.data.value?.id === id` (switching detail `A -> B` while A's PATCH is in flight MUST NOT pollute B).
      - Show success toast (`已标记为已解决` / `已重新打开`).
      - Invalidate any in-flight older GETs and force fresh reloads via `reset(true)` + `load()` on `overview` (for `unresolved_error_count`), `errors`, `operations` (for the new audit entry), and — only if `diagnostic.value === id` — `errorDetail`.
    - On error: if `opGen !== sessionGen`, discard silently; otherwise delegate to `reportError(reason)` (which suppresses `isAuthHandled`, clears dashboard and sets `deniedByServer = true` on 401/403, or toasts safe error without mutating local resolved state or faking success).
- `frontend/src/themes/classic/pages/admin/monitor/DashboardLogs.vue` & `DashboardDiagnostics.vue`:
  - When `canManage` is true, render a compact PrimeVue `Button` on each error row in `DashboardLogs.vue` and in the footer of the error detail `<Dialog>` in `DashboardDiagnostics.vue`:
    - Unresolved (`!item.is_resolved`):「标记已解决」(`icon="pi pi-check"`, `severity="success"`, `outlined`/`text`, `size="small"`);
    - Resolved (`item.is_resolved`):「标为未解决」(`icon="pi pi-replay"`, `severity="secondary"`, `text`, `size="small"`);
    - Disabled/loading while `resolvingErrorIds[item.id]` is true; hidden completely for `monitor:view`-only users without `monitor:manage`.
  - In `DashboardLogs.vue` Important Operations timeline, display `item.nickname?.trim() || item.username || \`用户 #${item.user_id}\`` as the operator name.

## 4. Safe Markdown Footer Links & PrimeVue Carousel Home Banner (Items 10, 14)

### 4.1 Safe Inline Markdown Links in `site.basic.footer` (Item 10)
- Backend `backend/crates/rhenium-user/src/config/validation.rs`: increase `site.basic.footer` character limit from `256` to `512` (keeping `site_name <= 64`, `subtitle <= 128`, NUL rejection, and revision concurrency intact).
- Frontend `frontend/src/features/admin/systemSettings/values.ts` & `SettingsBasics.vue`: update `footer` limit to `512` characters.
- Pure safe tokenizer `parseFooterSegments(footer: string)` in `frontend/src/features/site/presentation.ts`:
  - Matches inline Markdown links `[label](href)` (non-empty trimmed `label`, balanced non-whitespace `href` without nested `[`/`]`).
  - Validates every `href` strictly via existing `safeSiteLink(href)` (`https://`, `http://`, or safe internal `/path` — rejecting `javascript:`, `data:`, `vbscript:`, `//evil`, credentials in URL, backslashes, or control characters).
  - Returns an ordered array of `{ kind: 'text'; text: string } | { kind: 'link'; label: string; href: string; external: boolean }`.
  - Any malformed syntax, empty label, or rejected URL stays literal plain text (`kind: 'text'`) — **ZERO `v-html` anywhere**.
- Rendering:
  - Shared tiny presentational component or helper in `HomePage.vue` and `SettingsBasics.vue` renders `text` segments as text nodes, external `http(s)://` links as `<a :href="seg.href" target="_blank" rel="noopener noreferrer" class="text-primary hover:underline font-medium">`, and internal `/` links as `<RouterLink :to="seg.href" class="text-primary hover:underline font-medium">`.
  - `SettingsBasics.vue` displays a concise syntax hint (`支持 Markdown 链接，例如 Powered by [Rhenium](https://github.com/ThackerayEnoch/Rhenium)，最多 512 字符`) and a live preview panel below the textarea when `value.footer` is non-empty.

### 4.2 PrimeVue `Carousel` Home Banner Without Nav Buttons (Item 14)
- Refactor `frontend/src/themes/classic/pages/SiteHomeBanner.vue` to use PrimeVue `<Carousel>` (`primevue/carousel`):
  - Props: `:value="available"`, `:numVisible="1"`, `:numScroll="1"`, `:showNavigators="false"` (ZERO prev/next arrow buttons and ZERO「上一张」「下一张」buttons!), `:showIndicators="available.length > 1"`, `:circular="available.length > 1"`, `:autoplayInterval="available.length > 1 ? 5000 : 0"`.
  - Each slide renders inside a clean Aura + Tailwind rounded container with optional safe link (`safeSiteLink`), `referrerpolicy="no-referrer"`, `object-cover` banner image (`h-64 sm:h-72 lg:h-80 w-full`), subtle caption bar when `slotProps.data.title` is present, and `@error="failed(slotProps.data.image_url)"` removing broken images.
  - When `available.length === 0`, renders the fallback `welcomeImage` (`logo.png`) in the same clean rounded frame.
  - Clean styling for PrimeVue indicator dots in both Light and Dark themes; zero horizontal overflow at `390×844` and `1440×900`.

## 5. RBAC Role Hierarchy, Grants & Migration `0014` (Item 11)

### 5.1 Canonical Role Rank Order
- Define a single canonical rank helper in `backend/crates/rhenium-user/src/shared.rs` (and mirror in `frontend/src/features/admin/access.ts`):
  - `sysadmin` => `5`
  - `admin` => `4`
  - `problem_editor` => `3`
  - `teacher` => `2`
  - `collaborator` => `1`
  - `user` => `0`
  - any unknown/custom role code => `0`
- Effective rank for any multi-role user = `roles.iter().map(role_rank).max().unwrap_or(0)`.

### 5.2 User Edit Hierarchy Enforcement (`PUT /api/admin/users/{id}`) & Consistent Admin Projection
- **Role Scope Boundary (Actor vs Target)**:
  - **Actor effective roles & permissions**: ALWAYS derived from `tx_check::actor(transaction, &actor)` (enabled roles `r.is_enabled = TRUE` and enabled permissions only) — a disabled role never grants an actor extra rank or permission.
  - **Target protection role set**: ALWAYS derived from **ALL roles bound to the target** (`SELECT r.code FROM user_role ur JOIN role r ON r.id = ur.role_id WHERE ur.user_id = $1`, including disabled roles `r.is_enabled = FALSE`), so disabling a high-rank role never weakens protection on accounts still bound to it.
  - **Consistent Admin-only Batch Projection (`AdminUserDto.max_role_rank`)**:
    - Keep `AdminUserDto.roles: Vec<RoleBadgeDto>` (enabled badges via `load_role_badges`) and public profile (`GET /api/users/{id}`, `profile/mod.rs`) completely unchanged.
    - Add an additive field `pub max_role_rank: u8` on `AdminUserDto` (synced to `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`), batch-computed ONLY inside `rhenium-user/src/admin/` via a single batch query `SELECT ur.user_id, r.code FROM user_role ur JOIN role r ON r.id = ur.role_id WHERE ur.user_id = ANY($1)` (and single-user query in `update_user`; `0` for newly created `user`-only accounts in `create_user`/`batch_import`).
    - Thus when a target holds `[user (enabled), admin (disabled)]` or `[user (enabled), problem_editor (disabled)]`, `AdminUserDto.max_role_rank` reports `4` or `3` respectively, ensuring frontend `canUpdate` and `canAssign` match backend protection 1-to-1 without changing public profiles or actor effective permissions.
- In `backend/crates/rhenium-user/src/admin/service.rs::update_user`:
  - Inside the database transaction (after `lock_sysadmin_role` and `SELECT ... FROM user_account WHERE id = $1 FOR UPDATE`):
    1. Load fresh committed `actor = tx_check::actor(transaction, &actor).await?` (enabled roles/permissions only) and require `perm::USER_UPDATE`.
    2. Load ALL committed role codes bound to target: `SELECT r.code FROM user_role ur JOIN role r ON r.id = ur.role_id WHERE ur.user_id = $1`.
    3. Compute `actor_rank = max_role_rank(&actor.roles)` and `target_rank = max_role_rank(&target_roles)`.
    4. If `actor_rank < target_rank`, return HTTP 403 `ErrorCode::PermForbidden` (`"无权修改更高权限的用户"`) with zero DB writes and zero session revocations.
    5. Preserve existing last-active-`sysadmin` protection (cannot disable or expire the last active `sysadmin`).
  - Concrete matrix:
    - `sysadmin (5)` edits: `sysadmin`, `admin`, `problem_editor`, `teacher`, `collaborator`, `user` (all allowed, subject to last-sysadmin rule).
    - `admin (4)` edits: `admin`, `problem_editor`, `teacher`, `collaborator`, `user` (allowed); `sysadmin` (enabled or disabled) → 403.
    - `problem_editor (3)` (if granted `user:update`) edits: `problem_editor`, `teacher`, `collaborator`, `user` (allowed); `admin`/`sysadmin` → 403.
    - `teacher (2)` edits: `teacher`, `collaborator`, `user` (allowed); `problem_editor` (enabled or disabled), `admin`, `sysadmin`, or multi-role `[user, problem_editor]` → 403.
    - Unknown role (`custom_role`) has rank `0`; an actor without `user:update` gets 403 even on equal-or-lower targets with zero DB writes and zero revocations.

### 5.3 Role Assignment Restriction (`PUT /api/admin/users/{id}/roles`)
- In `backend/crates/rhenium-user/src/rbac/mod.rs` & `service.rs::update_user_roles`:
  - Inside transaction after `tx_check::actor(tx, &actor)`:
    1. Require `perm::ROLE_ASSIGN`.
    2. Compute `actor_is_sysadmin = PolicyGuard::is_sysadmin(&actor)` and `actor_is_admin = actor.roles.iter().any(|c| c == role::ADMIN)` (enabled actor roles only).
    3. Load ALL currently bound target role codes (`current`, including disabled roles) and enforce `can_manage_role_set(actor_is_sysadmin, actor_is_admin, &current, &roles)`:
       - If `actor_is_sysadmin`: `true` (last-active-`sysadmin` check still applies).
       - Else if `actor_is_admin`: `true` iff neither `current` (including any disabled `admin`/`sysadmin` binding) nor `requested` contains `role::SYSADMIN` or `role::ADMIN` (i.e., `admin` can manage/assign `problem_editor`, `teacher`, `collaborator`, `user` on targets with `max_role_rank < 4` only).
       - Else (including `problem_editor`, `teacher`, `collaborator`, `user` even if custom-granted `role:assign`): `false` → HTTP 403 `ErrorCode::PermForbidden` (`"仅管理员和系统管理员可分发权限"`) with zero DB writes and zero session revocations.
- Mirror exact rules in `frontend/src/features/admin/users.ts`:
  - Define `targetRank(row: AdminUser) = typeof row.max_role_rank === 'number' ? row.max_role_rank : maxRoleRank(row.roles)` (backend `AdminUserDto.max_role_rank` is authoritative, covering disabled high-rank bindings).
  - `canUpdate(row)` requires `permits('user:update') && maxRoleRank(user) >= targetRank(row)`.
  - `canAssign(row)` requires `permits('role:assign') && canOpenAdminPage(user, 'Roles') && (isSysadmin(user) || (isAdmin(user) && targetRank(row) < 4))`.
  - `roleOptions` filters out `sysadmin` and `admin` unless `isSysadmin(user)`.

### 5.4 Migration `0014_rbac_role_hierarchy_and_grants.sql` & Consolidated DB Sync
- Create `db/migrations/0014_rbac_role_hierarchy_and_grants.sql` (no foreign keys, fully idempotent, matching exact `session_revocation_outbox` append-only DDL in `db/migrations/0006_cache_version_epochs.sql` and `rhenium-infra/src/epoch.rs:168`):
  ```sql
  DO $$
  DECLARE
      affected_roles BIGINT[];
      affected_users BIGINT[];
  BEGIN
      LOCK TABLE public.role_permission IN SHARE ROW EXCLUSIVE MODE;

      WITH inserted AS (
          INSERT INTO public.role_permission (role_id, permission_id)
          SELECT r.id, p.id
          FROM public.role AS r
          JOIN public.permission AS p ON
              (r.code = 'teacher' AND p.code = 'user:update')
              OR (r.code = 'admin' AND p.code = 'role:assign')
          ON CONFLICT (role_id, permission_id) DO NOTHING
          RETURNING role_id
      )
      SELECT ARRAY(SELECT DISTINCT role_id FROM inserted ORDER BY role_id) INTO affected_roles;

      IF COALESCE(array_length(affected_roles, 1), 0) > 0 THEN
          INSERT INTO public.cache_epoch (scope, entity_id)
          VALUES ('rbac_global', 0)
          ON CONFLICT (scope, entity_id) DO UPDATE
          SET version = cache_epoch.version + 1, updated_at = NOW();

          SELECT ARRAY(
              SELECT DISTINCT ur.user_id
              FROM public.user_role AS ur
              WHERE ur.role_id = ANY(affected_roles)
              ORDER BY ur.user_id
          ) INTO affected_users;

          IF COALESCE(array_length(affected_users, 1), 0) > 0 THEN
              INSERT INTO public.cache_epoch (scope, entity_id)
              SELECT scope, uid
              FROM unnest(affected_users) AS uid
              CROSS JOIN (VALUES ('user_authz'), ('user_profile')) AS s(scope)
              ON CONFLICT (scope, entity_id) DO UPDATE
              SET version = cache_epoch.version + 1, updated_at = NOW();

              WITH bumped_sessions AS (
                  INSERT INTO public.cache_epoch (scope, entity_id)
                  SELECT 'user_session', uid
                  FROM unnest(affected_users) AS uid
                  ON CONFLICT (scope, entity_id) DO UPDATE
                  SET version = cache_epoch.version + 1, updated_at = NOW()
                  RETURNING entity_id, version
              )
              INSERT INTO public.session_revocation_outbox (user_id, min_session_epoch)
              SELECT entity_id, version FROM bumped_sessions;
          END IF;
      END IF;
  END;
  $$;
  ```
  - **Append-only outbox invariant**: Does NOT add any unique constraint on `session_revocation_outbox.user_id` and NEVER overwrites or deletes existing pending outbox rows; appends strictly one `(user_id, min_session_epoch)` row per affected user (so a user holding BOTH `teacher` and `admin` has `user_authz`/`user_profile`/`user_session` incremented strictly ONCE and one outbox row appended whose `min_session_epoch` equals the new `user_session` epoch).
  - **Fresh DB parity**: When `0001..0014` runs on an empty DB before seed, `role`/`permission` are empty → `affected_roles` is empty → `rbac_global` stays `1`, matching `DB_init.sql` and `schema.sql + seed`!
  - **Existing DB upgrade**: Inserts only missing `(teacher, user:update)` / `(admin, role:assign)` rows (leaving unaffected roles and users untouched when one grant already existed), advances epochs and appends outbox rows only for newly affected users; repeat execution updates 0 rows and touches 0 epochs or outbox rows.
- Sync `db/seed/001_init_rbac_languages.sql` (adding `'user:update'` to `teacher` and `'role:assign'` to `admin`), regenerate `db/DB_init.sql` via `--emit-init`, update `db/schema.sql` header/comments (`0001..0014`), update `backend/crates/rhenium-auth/src/rbac_tests.rs`, and extend `scripts/tests/system-config-migration.sh` with:
  1. 3-path fresh DB parity (`migrations + seed`, `DB_init.sql`, `schema.sql + seed`);
  2. Real pre-0014 populated upgrade with an existing pending outbox row, single-missing-grant scenario, dual-role (`teacher` + `admin`) user, unaffected `user`, and zero-write replay;
  3. Pre-existing single-grant upgrade → compensating rollback → re-upgrade reversibility verification (on isolated temporary PG only).

## 6. `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` Compose Wiring (Item 12)

- Add `ADMIN_BATCH_FIXED_INITIAL_PASSWORD: ${ADMIN_BATCH_FIXED_INITIAL_PASSWORD:-}` to `rhenium-api.environment` ONLY (never `rhenium-judger`) in both `deploy/compose.dev.yml` and `deploy/compose.prod.yml`.
- Document commented optional placeholder `# ADMIN_BATCH_FIXED_INITIAL_PASSWORD=` (explaining it must satisfy the password policy and is never committed or exposed to the browser) in `.env.example` and `.env.prod.example`.
- Verify via offline `docker compose config` rendering (both unset and set with a test value) that `rhenium-api` receives the value and `rhenium-judger` does not.

## 7. Compatibility, Rollout Ordering, Reversible Rollback, Division of Labor & Verification

- **Backwards Compatibility**:
  - Adding optional `nickname: Option<String>` to `OperationLogDto` and `max_role_rank: u8` to `AdminUserDto` are strictly additive (public profile `UserProfileDto` is untouched).
  - Widening `site.basic.footer` to 512 chars and supporting Markdown `[text](url)` is 100% backwards-compatible with plain-text footers.
  - `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` defaults to empty (disabled) when unset.
- **Cutover & Rollout Ordering for `0014` (Mandatory Safety Sequence)**:
  - Pre-Item-58 `rhenium-api` binaries only protect `admin`/`sysadmin` in `update_user` (not `problem_editor` or rank hierarchy) and MUST NOT serve admin user/role write traffic once `(teacher, user:update)` / `(admin, role:assign)` are granted.
  - **Upgrade procedure**:
    1. Stop/drain old `rhenium-api` write instances (or block admin user/role write routes) before running `0014`.
    2. Record the pre-0014 grant snapshot for `('teacher','user:update')` and `('admin','role:assign')` so the exact newly inserted delta (`added_by_0014`) is known prior to applying `0014`.
    3. Apply `0014_rbac_role_hierarchy_and_grants.sql` (which records version `14` in `public.schema_migrations`, inserts missing grants, advances epochs, and appends `session_revocation_outbox` rows).
    4. Deploy and start the new `rhenium-api` carrying strict hierarchy & `sysadmin`/`admin`-only `role:assign` guards (which drains `session_revocation_outbox` to invalidate stale Redis sessions), then re-open write traffic.
- **Reversible Rollback & Re-Upgrade Procedure**:
  1. Stop/drain write traffic before revoking grants or restoring the old binary.
  2. In a single database transaction, revoke **ONLY** the grants in `added_by_0014` that were newly inserted by `0014` and have NOT been intentionally retained/modified by operators since (preserving any grant that already existed pre-0014!), bump `cache_epoch('rbac_global', 0)` plus `user_authz`, `user_profile`, `user_session` and append `session_revocation_outbox(user_id, min_session_epoch)` for users whose roles lost a grant, and delete version `14` from `public.schema_migrations`.
  3. Roll back the application binary **and** seed script together — do NOT run the post-Item-58 `db/seed/001_init_rbac_languages.sql` against a rolled-back deployment, as the updated seed contains both grants and would re-apply them.
  4. When re-upgrading later, re-running `0014` idempotently re-applies only missing grants without duplicating or losing pre-existing grants.
- **Execution Split**:
  - **Gate `G0.0`**: Pause after `GPT6.3` `PLAN_APPROVED` for explicit Owner approval before starting Block 1.
  - **Block 1 (Codex Worker)**: Backend + DB `0014` + consolidated DB files + Compose/env templates + synced OpenAPI/TS contracts + Rust/PG/migration/Compose tests → `GPT6.3` `FINAL_APPROVED` → local `git commit`.
  - **Block 2 (Gemini Directly per Owner Instruction)**: Frontend UI redesign & bug fixes + Vitest + Headless Chromium matrix (`390×844` & `1440×900` Light/Dark, `/tmp/rhenium-item58-browser/`) → `GPT6.3` `FINAL_APPROVED` → local `git commit` → OpenSpec archive → Final `git push` Owner gate.
- **Live DB Safety**: Never touch the Owner's live local PostgreSQL during implementation or testing; all DB tests run against isolated temporary PostgreSQL instances.
