# Design: Part A — Classic Navigation, Toast Layering, Ranking Privacy, Language Order & Unified Profile Tabs

## 1. Language Catalog Order & Creation Defaults (Item 6 / Q2)

### 1.1 Migration `0012_reorder_language_catalog.sql`
- Single idempotent `DO $$ ... END $$;` block (no explicit `BEGIN`/`COMMIT`, compatible with `psql -1` and `scripts/lib/db-migrate.sh`):
  - `LOCK TABLE public.language IN SHARE ROW EXCLUSIVE MODE;`
  - Update `sort_order` strictly by canonical `name` for the 12 languages:
    1. `'C 11'` → `10`
    2. `'C++ 11'` → `20`
    3. `'Python 3'` → `30`
    4. `'Java 17'` → `40`
    5. `'Rust'` → `50`
    6. `'Go'` → `60`
    7. `'C 11 With O2'` → `70`
    8. `'C++ 11 With O2'` → `80`
    9. `'C++ 17'` → `90`
    10. `'C++ 17 With O2'` → `100`
    11. `'C++ 20'` → `110`
    12. `'C++ 20 With O2'` → `120`
  - Only rows where `l.sort_order IS DISTINCT FROM v.sort_order` are updated.
  - Only when `EXISTS (SELECT 1 FROM updated)` does it bump `cache_epoch('languages_global', 0)` (`version = cache_epoch.version + 1, updated_at = NOW()`), ensuring zero writes on repeat runs.
- Mirror exact `sort_order` in `db/seed/001_init_rbac_languages.sql`, regenerate `db/DB_init.sql` via `bash scripts/tests/system-config-migration.sh --emit-init > db/DB_init.sql`, update `db/schema.sql` header/notes (`0001 - 0012`), and register `0012_reorder_language_catalog.sql` in `backend/apps/rhenium-api/tests/live_e2e.rs`.

### 1.2 Creation Default Languages (`C` + `C++`, No O2)
- Add `defaultAllowedLanguageIds(languages: readonly Pick<Language, 'id' | 'name'>[]): number[]` in `frontend/src/features/problems/languages.ts`:
  - Picks IDs matching `'C 11'` and `'C++ 11'` in catalog order (`C`, `C++`); falls back to all enabled IDs only if neither exists in a minimal test fixture.
- Wire into create mode only in `problemEditor.ts` (`!editing`) and `contestForm.ts` (`contestId === undefined && copyFrom === undefined`); edit and copy modes preserve hydrated `language_ids`.

---

## 2. Ranking Privacy, Public Profile Email & Role-Exempt Feature Gates (Items 4, 14, 15 / Q2, Q4, Q5)

### 2.1 Global Ranking `username` Removal (Item 4 / Q2)
- `backend/crates/rhenium-user/src/profile/{dto.rs, mod.rs}`:
  - Remove `pub username: String` from `UserRankItemDto` and omit `ua.username` from `RankRow` and `load_rank_page`.
  - Bump default-page Redis cache epoch tuple in `rank()` from `"v2_e0"` to `"v3_e0"` so legacy `v2_e0` entries containing `username` are bypassed immediately.
  - Contest ranking endpoints and `RankingComponent.vue` remain untouched.

### 2.2 Public User Profile `email` Exposure & Shared Versioned Cache Tag (Item 14 / Q4)
- `backend/crates/rhenium-user/src/profile/{dto.rs, mod.rs}` and `backend/crates/rhenium-user/src/rbac/service.rs`:
  - Add `#[serde(default)] pub email: Option<String>` to `PublicUserProfileDto` and select `ua.email` in `PROFILE_QUERY` / `ProfileRow`.
  - Define ONE shared helper `pub(crate) fn user_profile_cache_tag(id: UserId) -> String` returning `format!("{}_v2_{}", Block1CacheFamily::UserProfile.tag_prefix(), id.get())` (and `pub(crate) fn user_profile_epoch_key(id: UserId, user_create: i64, user_profile: i64) -> String` returning `format!("{}_e{user_create}_{user_profile}", user_profile_cache_tag(id))`).
  - Use this shared helper in BOTH `profile/mod.rs` (`get_public_profile`, keeping dual epochs `("user_create", 0)` and `("user_profile", id.get())`) AND `rbac/service.rs:193` (building `old_tags` when role updates bump `user_profile` epoch so stale `v2` epoch payloads are actively deleted from Redis alongside `RedisKey::UserProfile(id)`!).
  - Update existing cache integration tests (`backend/apps/rhenium-api/tests/cache_block1/acceptance.rs:88,425` and `part2_stats_and_progress.rs:375`) to test real `v2` profile warmup → role update clearing old-epoch `v2` cache → fresh read hitting new epoch, and real `v3_e0` rank cache (retaining legacy unversioned / `v2_e0` keys strictly as backward-compatibility fixtures proving bypass).

### 2.3 Privileged Role Exemption & Exact Transaction/Session Error Precedence (Item 15 / Q5)
- `backend/crates/rhenium-user/src/config/policy.rs`:
  - Explicit positive allowlist helper:
    ```rust
    pub fn is_profile_policy_exempt(roles: &[String]) -> bool {
        roles.iter().any(|role| {
            matches!(
                role.as_str(),
                "sysadmin" | "admin" | "problem_editor" | "teacher"
            )
        })
    }
    ```
  - Only `sysadmin`, `admin`, `problem_editor`, and `teacher` (including mixed-role accounts holding at least one exempt role alongside `user`/`collaborator`) are exempt from `Feature::ProfileUpdate` and `Feature::AvatarUpload` when closed (`false`). `collaborator`, `user`, and unknown/empty roles are fail-closed. When reopened (`true`), all roles proceed under normal permission & validation rules (`user:update:nickname`, etc.). `Feature::Submission` and `Feature::IssueFeedback` (including `POST /api/uploads/issue`) have ZERO role exemption.
- **`PUT /api/users/me` (`profile/mod.rs`)**:
  - Inside the `FOR UPDATE` transaction, run `let session = rhenium_auth::authz::tx_check::actor(transaction, &session).await?;` FIRST (so revoked/expired sessions fail with `401 AuthTokenExpired`, never bypassed).
  - If `nickname_changed`, enforce `PolicyGuard::require_permission(&session, perm::USER_UPDATE_NICKNAME)?`.
  - Only when `!is_profile_policy_exempt(&session.roles)`, enforce `require_feature(&mut **transaction, Feature::ProfileUpdate).await?`.
- **`POST /api/users/me/avatar` (`upload/service.rs`) — Strict Lock & Precedence Rules**:
  1. **Pre-storage admission check** (zero disk write when blocked): load fresh committed roles via `load_authoritative_user_rbac` (checking active session/epoch first so already-expired sessions return `401 AuthTokenExpired` before touching disk); if `!is_profile_policy_exempt(&facts.roles)`, enforce `require_feature(&pool, Feature::AvatarUpload).await?` BEFORE calling `upload.store(UploadCategory::Avatar)`.
  2. **In-transaction authoritative re-check** (after `upload.store` writes temp file and `SELECT avatar_url ... FOR UPDATE` acquires row lock — admission visibility semantics, no lock added on `system_config`):
     - Step A: `let fresh = rhenium_auth::authz::tx_check::actor(transaction, &actor).await?;`
       - Because real RBAC demotion (`rbac::service::update_user_roles`) advances `user_session` epoch, when a privileged caller passes pre-storage check and real RBAC demotion commits **before the avatar row lock and Step A re-check**, Step A observes the advanced `user_session` and fails with **`401 AuthTokenExpired`**!
     - Step B: `if !is_profile_policy_exempt(&fresh.roles) { require_feature(&mut **transaction, Feature::AvatarUpload).await?; }`
       - When a non-exempt caller (`collaborator`/`user`) with a valid session passes pre-storage check while open and `allow_avatar_upload` is flipped from `true` → `false` **before Step B reads committed policy**, Step B observes `false` and fails with **`403 FeatureDisabled` (`feature = "avatar_upload"`)**!
       - Per existing admission semantics (`system-configuration`), a policy closure committed **after** Step B has already read `true` does not retroactively abort the admitted upload; the subsequent non-exempt request MUST be rejected with `403 FeatureDisabled` and zero disk write.
     - On **either** rollback error (Step A `401` or Step B `403`), the transaction rolls back (prior `avatar_url` untouched, ZERO upload-caused `user_profile` epoch increment), and the post-transaction error handler deletes the newly written temporary file while leaving any prior avatar file untouched!
- **Contracts**: Run `make sync-contracts && make verify-contracts` (OpenAPI path/op count stays `96`/`117`).

---

## 3. Classic Frontend UX, Topbar, Toast, Ranking & Unified Profile (Items 1–7, 13–15, 21)

### 3.1 Disable Topbar `<MegaMenu>` Arrow-Key Navigation & Polish Avatar/Menu (Items 1, 13)
- `frontend/src/themes/classic/layout/AppTopBar.vue`:
  - Intercept `ArrowLeft`, `ArrowRight`, `ArrowUp`, `ArrowDown` in capture phase (`@keydown.capture`) on the `<MegaMenu>` container calling `event.stopPropagation()` (NOT `preventDefault()` so page scrolling still works!) so PrimeVue `<MegaMenu>` never runs `onArrowLeftKey`/`onArrowRightKey`.
  - Blur active focus inside `<MegaMenu>` on nav link click and route navigation (`watch(() => route.fullPath)`). Keep `Tab`/`Shift+Tab`/`Enter`/`Escape` intact.
  - Render user avatar (`safeAvatarUrl(user.avatar_url)`) inside the topbar account trigger button with reactive `avatarFailed` fallback to `<i class="pi pi-user"></i>` (reset when `avatarUrl` changes).
  - Style dropdown account header cleanly (`px-3 py-2.5 mb-1 border-b` with avatar/icon, bold `nickname`, subtle `@username`) and route「安全设置」to `{ path: `/users/${user.id}`, query: { tab: 'security' } }`.

### 3.2 TopCenter Toast Offset Below Fixed Topbar (Item 21)
- `frontend/src/app/App.vue`:
  - Add `:pt="{ root: { class: 'rhenium-toast-root' } }"` to the single `<Toast position="top-center" ... />` with unscoped `.p-toast.p-toast-top-center.rhenium-toast-root { top: 5.25rem; z-index: 2000; max-width: calc(100vw - 2rem); overflow-wrap: anywhere; }` so notifications always clear the `4rem–4.5rem` fixed topbar across Classic, Admin, and Auth layouts.

### 3.3 Problem Detail Tags, Submissions Empty State, Ranking Layout & Contest Tooltip (Items 2, 3, 4, 5, 7)
- `ProblemStatement.vue`: change `类型: ACM` `<Tag>` from `severity="danger"` to `severity="warn"`; remove `栈限制` `<Tag>` completely.
- `StatusIndex.vue`: replace bare empty text with centered PrimeVue + Tailwind empty-state panel (icon badge `pi pi-inbox`, heading, contextual hint for contest vs practice).
- `RankingPage.vue`: widen root `<section>` with `w-full max-w-7xl mx-auto`; remove `@{{ data.username }}`, showing only `nickname` + `<Avatar>` linked to `/users/${data.id}` (contest `RankingComponent.vue` untouched).
- `ContestForm.vue`: rewrite blue `?` access-mode tooltip to clear natural Chinese explaining `公开` / `私有` / `保护`.

### 3.4 Unified Profile with 5 Core Fields, Role-Exempt UI & Inline Security Tab (Items 14, 15)
- `PublicProfilePage.vue` (+ extracted `ProfileBasicInfoTab.vue` / `ProfileSecurityTab.vue` so every file stays `<= 500` lines), `ProfileSettingsPage.vue`, `frontend/src/features/portal/profile.ts`:
  - Basic Info tab displays the exact 5 fields (`昵称`, `学校`, `姓名`, `电子邮箱`, `个人简介`) with `—` fallback when empty.
  - Own profile supports inline「编辑资料」/「更改头像」inside Basic Info tab, syncing `auth.state.user` on save/upload; computes `isPolicyExempt` from the exact same 4-role allowlist (`sysadmin`, `admin`, `problem_editor`, `teacher`) so exempt roles stay enabled even when global flags are off or policy read fails, while `collaborator`/`user` remain gated.
  - Security tab renders inline inside `PublicProfilePage.vue` synced with `?tab=security` (`router.replace`), keeping the user on `/users/:userId?tab=security` without jumping to `/change-password`.
  - `/settings/profile` redirects authenticated users cleanly to `/users/${auth.state.user.id}`.

---

## 4. Compatibility, Cutover, Rollback & Level 3 Approval

1. **Non-Releasable Intermediate Commit Boundary (Block A1 vs A2)**:
   - Block A1 removes `username` from `GET /api/users/rank`. Therefore **Block A1 is an intermediate local commit and MUST NOT be deployed alone** while older frontends (expecting `rank.username`) or older API instances (still warming `v2_e0` with `username`) are serving traffic.
   - **Upgrade cutover**: deploy A1 (API) and A2 (Frontend) together, apply `0012_reorder_language_catalog.sql`, and drain all pre-Part-A API instances before declaring ranking username privacy active.
   - **Observable upgrade verification**: after draining old instances, `GET /api/users/rank?page=1&page_size=20` and `?page=1&page_size=10` omit `"username"`, `GET /api/users/{id}` includes `"email"` via `user_profile_v2_{id}`, `GET /api/languages` returns the exact 12-language sequence starting with `C 11` / `C++ 11`, and `PUT /api/users/me` succeeds for `teacher` while returning `403 FeatureDisabled` for `user` when `allow_profile_update = false`.
2. **Rollback Plan & Observable Verification**:
   - **Application rollback (privacy/email/exemption)**: rolling back API + Frontend binaries to `d5a3c15` immediately switches public profile reads back to the unversioned `user_profile_{id}` tag (zero stale `email` exposure from `v2` keys) and rank reads back to `v2_e0`, and re-enables global non-exempt feature checks for all roles. Observable rollback verification: hitting `GET /api/users/{id}` omits `email` and `PUT /api/users/me` as `teacher` with `allow_profile_update = false` returns `403 FeatureDisabled`.
   - **Migration `0012` rollback**: `0012_reorder_language_catalog.sql` only updates `language.sort_order` (zero schema breaking change; fully compatible with older binaries, so NEVER delete or rewrite `schema_migrations` version 12). If reverting display order is explicitly required, run a forward compensating `UPDATE public.language SET sort_order = ...` + bump `cache_epoch('languages_global', 0)` and verify `GET /api/languages` reflects the restored order.
3. **Separated Level 3 Human Gates (`docs/standards/openspec-workflow.md`)**:
   - **Pre-Implementation Human Approval Gate (BEFORE Block A1)**: After independent plan review returns `PLAN_APPROVED`, execution MUST pause until Owner explicitly reviews `proposal.md`, delta specs, `design.md`, `tasks.md`, risks (explicitly including that all authenticated users can read `email` on `GET /api/users/{id}` and that `sysadmin`/`admin`/`problem_editor`/`teacher` bypass `allow_profile_update` and `allow_avatar_upload` closure), and the verification plan, and records explicit implementation approval on Item #57 before starting Block A1.
   - **Pre-Release / Push Human Approval Gate (AFTER Block A2 & Archive)**: Independent `FINAL_APPROVED` on A1 and A2 + OpenSpec archive + explicit human approval from Owner are required separately before any `git push` or production rollout.
