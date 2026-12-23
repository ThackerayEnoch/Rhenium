# Proposal: Part A — Classic Navigation, Toast Layering, Ranking Privacy, Language Order & Unified Profile Tabs

## Why

Owner requested a 21-item refinement batch (`Item #57`, room messages `acbe8c62` & `61d21b70`), split into three independent OpenSpec parts (Part A, Part B, Part C) with per-block independent review and local commits. Part A addresses 11 Classic UI and user/language catalog defects:
- PrimeVue `<MegaMenu>` in `AppTopBar.vue` responds to `ArrowLeft`/`ArrowRight` after clicking a navigation item (Item 1 / Q1).
- TopCenter `<Toast>` renders at `top: 20px` and gets occluded by the fixed top navigation bar (Item 21).
- `ProblemStatement.vue` renders `类型: ACM` in red (`danger`) and shows stack limit tags on contest problems (Items 2, 5).
- Empty contest submission lists show a bare text line instead of a styled empty-state panel (Item 3).
- Global ranking is cramped and exposes `@username` in both API and UI (Item 4 / Q2).
- Problem/contest creation defaults to all 12 languages instead of `C` + `C++` without O2, and language order needs reordering via `0012` (Item 6 / Q2).
- Contest access-mode tooltip wording is stiff (Item 7).
- Topbar user icon ignores uploaded avatars, dropdown username header is cramped, and「安全设置」navigates away to `/change-password` (Item 13).
- Public profile omits `email` and shows `username` instead of `nickname` + 5 core fields (Item 14 / Q4); global `allow_profile_update` / `allow_avatar_upload` toggles block privileged roles (`sysadmin`, `admin`, `problem_editor`, `teacher`) and Security settings leave `/users/{id}` instead of rendering inline in a Tab (Item 15 / Q5).

## What Changes

1. **Migration `0012_reorder_language_catalog.sql` & Language Defaults (Item 6 / Q2)**: Reorder the 12 canonical languages (`C 11` → `C++ 11` → `Python 3` → `Java 17` → `Rust` → `Go` → `C 11 With O2` → `C++ 11 With O2` → `C++ 17` → `C++ 17 With O2` → `C++ 20` → `C++ 20 With O2`), sync seed/`DB_init.sql`/`schema.sql`/`live_e2e.rs`, and default problem/contest creation to `C 11` + `C++ 11`.
2. **Ranking Privacy, Public Profile Email & Role-Exempt Feature Gates (Items 4, 14, 15 / Q2, Q4, Q5)**: Remove `username` from `UserRankItemDto` (rank cache key `v3_e0`), expose `email` on `PublicUserProfileDto` via shared `user_profile_cache_tag` (`user_profile_v2_{id}` across reads & RBAC cleanup), exempt `sysadmin`/`admin`/`problem_editor`/`teacher` from `ProfileUpdate`/`AvatarUpload` closure (distinguishing concurrent RBAC demotion `401 AuthTokenExpired` vs concurrent policy closure `403 FeatureDisabled`), and sync OpenAPI/TS contracts.
3. **Classic Frontend Polish (Items 1–7, 13–15, 21)**: Disable `<MegaMenu>` arrow-key nav & blur on route change, offset TopCenter Toast below topbar (`top: 5.25rem; z-index: 2000`), polish problem tags, contest empty submissions, wider nickname-only ranking, contest tooltip, topbar avatar/dropdown/Security link, and unified profile inline edit + inline Security tab.

## Capabilities

### Modified Capabilities
- `classic-global-notifications`: TopCenter Toast offset below fixed navbar (`top >= 5rem`, `z-index >= 2000`).
- `problem-tags-and-languages`: Canonical 12-language `sort_order` (`0012`) and `C 11`/`C++ 11` creation defaults (retaining read-only & `languages_global` epoch rules).
- `problem-catalog`: `AppTopBar.vue` arrow-key suppression, avatar fallback, dropdown header, Security tab link; `ProblemStatement.vue` yellow `warn` ACM tag and removal of stack-limit tag.
- `submission-lifecycle`: `StatusIndex.vue` centered PrimeVue + Tailwind empty-state panel with icon for empty contest/practice submissions.
- `contest-lifecycle-and-access`: `ContestForm.vue` clear natural access-mode `?` tooltip copy.
- `user-profile-and-ranking`: `GET /api/users/rank` omits `username` (`v3_e0`) & spacious nickname-only `RankingPage.vue`; `GET /api/users/{id}` returns `email` via shared `user_profile_v2_{id}` tag; unified `/users/{id}` 5-field display & inline Security tab.
- `user-auth-lifecycle`: `PUT /api/users/me` self-service profile policy exempts privileged roles (`sysadmin`, `admin`, `problem_editor`, `teacher`) when closed while still gating `collaborator`/`user` and preserving `user:update:nickname`.
- `system-configuration`: `allow_profile_update` and `allow_avatar_upload` enforce closure only on non-exempt callers while reopening restores standard permission checks.
- `media-uploads`: `POST /api/users/me/avatar` enforces privileged-role exemption with distinct `401 AuthTokenExpired` (concurrent RBAC demotion) and `403 FeatureDisabled` (concurrent policy closure) rollback paths, keeping issue uploads non-exempt.

## Impact

- **Database**: `db/migrations/0012_reorder_language_catalog.sql`, `db/seed/001_init_rbac_languages.sql`, regenerated `db/DB_init.sql`, updated `db/schema.sql`.
- **Backend**: `rhenium-user` (`profile`, `rbac/service.rs`, `config/policy.rs`, `upload/service.rs`), `rhenium-api` tests & synced contracts.
- **Frontend**: `App.vue`, `AppTopBar.vue`, `ProblemStatement.vue`, `StatusIndex.vue`, `RankingPage.vue`, `ContestForm.vue`, `PublicProfilePage.vue`, `ProfileSettingsPage.vue`, `problemEditor.ts`, `contestForm.ts`, `languages.ts`, `profile.ts`.
- **Out of Scope**: Items 16–18 & 20 (Part B); Items 8–12 & 19 (Part C).
