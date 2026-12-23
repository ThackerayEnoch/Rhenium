# Tasks: Part A — Classic Navigation, Toast Layering, Ranking Privacy, Language Order & Unified Profile Tabs

## Pre-Implementation Human Gate (Required Before Block A1)

- [x] **A0.0 Pause after `PLAN_APPROVED` for explicit Owner review & approval**
  - Present the approved `proposal.md`, delta specs, `design.md`, `tasks.md`, explicit risk disclosure (all authenticated users reading `email` on `GET /api/users/{id}`, privileged-role exemption for `sysadmin`/`admin`/`problem_editor`/`teacher`, and non-releasable intermediate Block A1), and verification plan to Owner on Item #57; record explicit Owner approval before starting Block A1.

## Block A1: Language Order Migration `0012`, Ranking Privacy, Public Profile Email, Role-Exempt Feature Gates & Contract Sync (Items 4, 6, 14, 15)

- [x] **A1.1 Add idempotent `0012_reorder_language_catalog.sql` and sync seed/init/schema DDL (Item 6 / Q2)**
  - `db/migrations/0012_reorder_language_catalog.sql`: single `DO` block locking `public.language`, updating `sort_order` to `C 11=10`, `C++ 11=20`, `Python 3=30`, `Java 17=40`, `Rust=50`, `Go=60`, `C 11 With O2=70`, `C++ 11 With O2=80`, `C++ 17=90`, `C++ 17 With O2=100`, `C++ 20=110`, `C++ 20 With O2=120`, bumping `cache_epoch('languages_global', 0)` only when rows change (zero writes on repeat run).
  - Sync `db/seed/001_init_rbac_languages.sql`, regenerate `db/DB_init.sql` via `bash scripts/tests/system-config-migration.sh --emit-init > db/DB_init.sql`, update `db/schema.sql` header/notes (`0001 - 0012`), and register `0012_reorder_language_catalog.sql` in `backend/apps/rhenium-api/tests/live_e2e.rs`.
  - Isolated PG test asserting exact 12-language order, `languages_global` epoch bump on change, zero writes on repeat run, and `DB_init.sql` byte parity (`--emit-init`).

- [x] **A1.2 Remove `username` from `GET /api/users/rank`, add `email` to `GET /api/users/{id}` with shared `v2` cache tag, and implement role-exempt `ProfileUpdate`/`AvatarUpload` gates + sync contracts (Items 4, 14, 15 / Q2, Q4, Q5)**
  - `backend/crates/rhenium-user/src/profile/{dto.rs, mod.rs}` & `backend/crates/rhenium-user/src/rbac/service.rs`:
    - Remove `username` from `UserRankItemDto`, bump default-page rank cache key to `"v3_e0"`.
    - Add `#[serde(default)] pub email: Option<String>` to `PublicUserProfileDto`, select `ua.email`, and extract shared `user_profile_cache_tag` (`user_profile_v2_{id}`) + epoch key builder used by BOTH `profile/mod.rs` (`get_public_profile`) and `rbac/service.rs:193` (stale `v2` epoch cleanup on role update).
  - `backend/crates/rhenium-user/src/config/policy.rs`: add explicit allowlist `is_profile_policy_exempt(roles: &[String]) -> bool` matching `sysadmin`, `admin`, `problem_editor`, `teacher` (fail-closed for `collaborator`, `user`, unknown/empty roles).
  - `backend/crates/rhenium-user/src/profile/mod.rs` (`update_profile`) & `backend/crates/rhenium-user/src/upload/service.rs` (`upload_avatar`):
    - Enforce `ProfileUpdate` / `AvatarUpload` only when closed AND `!is_profile_policy_exempt(&fresh_roles)`; preserve `user:update:nickname`, password, and admin boundaries; keep `Submission` and `IssueFeedback` (`POST /api/uploads/issue`) non-exempt for all roles.
    - In `upload_avatar`, run pre-storage admission check via committed RBAC state before disk write (zero file written for already-blocked non-exempt callers), and inside the `FOR UPDATE` transaction run `tx_check::actor` (Step A) BEFORE `require_feature` (Step B) under admission-visibility semantics (no lock added on `system_config`): real RBAC demotion committed before the row lock & Step A returns `401 AuthTokenExpired`, while `allow_avatar_upload` closure committed before Step B reads policy returns `403 FeatureDisabled` (both rolling back cleanly, deleting the new temp file, and leaving prior avatar/DB/upload-caused epoch untouched; closure committed after Step B admits the request does not abort it, and the next non-exempt upload fails with `403 FeatureDisabled` and zero disk write).
  - Run `make sync-contracts && make verify-contracts` (OpenAPI path/op counts stay `96`/`117`).
  - Unit & real-PG/Redis integration tests (including updating `tests/cache_block1/acceptance.rs:88,425` and `part2_stats_and_progress.rs:375`):
    1. Real `v3_e0` rank cache omitting `username` and bypassing stale `v2_e0` fixture;
    2. Real `v2` profile warmup → role update via `rbac::service` clearing old-epoch `v2` Redis data → fresh read hitting new epoch with `email` (bypassing old unversioned fixture, excluding `student_no`/`is_disabled`/`expire_at`);
    3. `PUT /api/users/me` with `allow_profile_update = false` & reopened `true`: during closure `sysadmin`/`admin`/`problem_editor`/`teacher` & mixed-role (`teacher` + `user`) succeed (still enforcing `user:update:nickname`), while `collaborator` and `user` get `403 FeatureDisabled`; after reopening (`true`), `collaborator`/`user` succeed under normal permissions and validation;
    4. `POST /api/users/me/avatar` with real sessions & deterministic synchronization points:
       - Path A (real RBAC demotion via `rbac::service` committed after pre-storage check & file write, BEFORE avatar row lock & Step A `tx_check::actor`) → `401 AuthTokenExpired`, temp file deleted, prior avatar & DB untouched, zero upload-caused `user_profile` epoch bump;
       - Path B (`allow_avatar_upload` flip `true → false` committed after pre-storage check & file write, BEFORE Step B `require_feature` read on valid `user` session) → `403 FeatureDisabled`, temp file deleted, prior avatar & DB untouched, zero `user_profile` epoch bump;
       - Path C (already-disabled initial admission for `collaborator`/`user`, including the next request after a post-Step-B closure) → `403 FeatureDisabled` with ZERO disk write;
       - `POST /api/uploads/issue` while `allow_issue_feedback = false` still returns `403 FeatureDisabled` for `sysadmin`/`teacher`.
  - *(Note: Block A1 is an intermediate local commit and MUST NOT be released independently of Block A2.)*

## Block A2: Classic Topbar, Toast Offset, Problem/Contest/Ranking Polish & Unified Profile Tabs (Items 1–7, 13–15, 21)

- [x] **A2.1 Disable topbar `<MegaMenu>` arrow-key navigation, fix TopCenter Toast vertical offset, and polish topbar avatar/dropdown (Items 1, 13, 21)**
  - `frontend/src/themes/classic/layout/AppTopBar.vue`: capture-phase `stopPropagation()` on `ArrowLeft`/`ArrowRight`/`ArrowUp`/`ArrowDown` inside `<MegaMenu>` (preserving page scroll) + blur nav item on click/route change; render user avatar with broken-image fallback to `pi-user`; polish account dropdown header; route「安全设置」to `/users/${user.id}?tab=security`.
  - `frontend/src/app/App.vue`: offset single TopCenter `<Toast position="top-center" />` below fixed topbar (`top: 5.25rem; z-index: 2000;`) via PassThrough/unscoped styling across Classic, Admin, and Auth layouts.
  - Vitest tests for `AppTopBar.vue` and `App.vue`.

- [x] **A2.2 Polish Problem Detail tags, Contest Submissions empty state, Global Ranking layout/privacy, Language creation defaults, and Contest access tooltip (Items 2, 3, 4, 5, 6, 7)**
  - `ProblemStatement.vue`: `类型: ACM` → `severity="warn"`; remove stack-limit `<Tag>`.
  - `StatusIndex.vue`: centered PrimeVue + Tailwind empty-state panel with `pi pi-inbox` icon and helpful copy.
  - `RankingPage.vue`: widen `<section>` to `w-full max-w-7xl mx-auto`; show only `nickname` + `<Avatar>` linking to `/users/${data.id}` (never `username`; leave `RankingComponent.vue` untouched).
  - `languages.ts`, `problemEditor.ts`, `contestForm.ts`: shared `defaultAllowedLanguageIds` selecting `['C 11', 'C++ 11']` on create mode only (preserving edit/copy selections).
  - `ContestForm.vue`: natural Chinese access-mode `?` tooltip copy.
  - Vitest tests covering all 6 adjustments.

- [x] **A2.3 Unify Profile Page with 5 core fields, privileged-role UI exemption, and inline Security Tab + focused Headless Chromium check (Items 14, 15)**
  - `PublicProfilePage.vue` (+ extracted subcomponents keeping all files `<= 500` lines), `ProfileSettingsPage.vue`, `frontend/src/features/portal/profile.ts`:
    - Display `昵称`, `学校`, `姓名`, `电子邮箱`, `个人简介` on Basic Info tab for both own and others' profiles;
    - Inline edit/avatar on own profile syncing `auth.state.user`; privileged-role UI exemption (`sysadmin`, `admin`, `problem_editor`, `teacher`, including mixed roles) while keeping `collaborator`/`user` gated and `user:update:nickname` respected;
    - Inline「安全设置」Tab synced with `?tab=security` without route jump to `/change-password`;
    - Redirect `/settings/profile` cleanly to `/users/${auth.state.user.id}`.
  - Vitest tests + focused Headless Chromium matrix (`390×844` & `1440×900` Light/Dark, `/tmp/rhenium-part-a-browser/`) asserting `toastRect.top >= topbarRect.bottom`, topbar arrow keys do not navigate, widened nickname-only ranking, yellow ACM tag & no stack tag, styled empty submissions, topbar avatar fallback, and unified profile inline Security tab.

## Verification Plan & Known Baseline Debt

- **OpenSpec Gate**: `make openspec-check`
- **Block A1 Gates**: `git diff --check`, `make fmt-check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, isolated PG/Redis integration tests (`0012`, `DB_init.sql` parity, `v3_e0` rank, `v2` profile + RBAC cleanup, Path A/B/C avatar concurrency & profile exemption), `make sync-contracts && make verify-contracts`.
- **Block A2 Gates**: `git diff --check`, `cd frontend && pnpm run check`, `cd frontend && pnpm exec tsc --noEmit`, targeted + full `cd frontend && pnpm run test` (reporting pre-existing `App.test.ts:128,152`), `cd frontend && pnpm run build`, focused Headless Chromium check, all modified/new source files `<= 500` lines.
- **Separated Human Gates**: (1) Pre-implementation Owner review & explicit approval after `PLAN_APPROVED` before starting Block A1; (2) Pre-release / push Owner approval separately after A1 & A2 `FINAL_APPROVED` and OpenSpec archive (coordinate A1+A2 cutover and drain old API instances).
- **Known Baseline Debt**: `frontend/src/app/App.test.ts:128,152` (2 pre-existing Vitest failures); 27 pre-existing generic Playwright E2E failures remain out of scope.
