# Proposal: Polish Submissions Filter, Contest Form Crash, Aura Error/Submit/Carousel Views, Monitor Resolve/Nickname, Footer Links, RBAC Hierarchy & Fixed Password Compose Wiring (Items 5–14)

## Why

Following Owner feedback (`23357e28`) and Q1–Q3 confirmation (`6e28c0de`) on Item #58, Rhenium requires 9 coordinated bug fixes, authorization upgrades, and PrimeVue Aura + TailwindCSS UI improvements (Item 13 regarding legacy HUSTOJ MySQL configuration was answered directly from existing `.env*.example` and Compose wiring):

1. **Item 5 (Submission `problem_id` Filtering)**: `/submissions?problem_id=2521` currently has zero automated backend/frontend filter tests and lacks a visible problem filter control/indicator on `StatusIndex.vue`; we must verify and fix any end-to-end `problem_id` filtering failure and surface a clean PrimeVue problem filter bar.
2. **Item 6 (Contest Form Lineup Crash)**: Clicking「点击编辑比赛题目」throws `ReferenceError: lineupError is not defined` in `ContestLineupDialog.vue:176`, crashing into the global `ErrorState` screen; `ContestForm.vue:400` also references an undestructured `createdId` after creating a contest.
3. **Item 7 (Error Page Redesign)**: `ErrorState.vue` renders a bare `!` placeholder box and needs a modern PrimeVue Aura + TailwindCSS error card matching light and dark themes.
4. **Item 8 (Code Submission Dialog Redesign)**: `ProblemSubmission.vue`'s code submission modal uses deprecated `Dropdown`, a raw editor layout, and `:tab-size="40"`; it should be redesigned into a crisp, modern PrimeVue Aura + TailwindCSS IDE-style modal.
5. **Item 9 (Dashboard Error Resolve & Operation Actor Nickname)**: `DashboardLogs.vue` and `DashboardDiagnostics.vue` do not yet expose the existing `PATCH /api/admin/monitor/errors/{id}/resolve` action, and `GET /api/admin/monitor/operation-logs` returns only `username` instead of the actor's `nickname`.
6. **Item 10 (Footer Links)**: `site.basic.footer` renders plain text only; admins need safe link support (e.g., `Powered by [Rhenium](https://github.com/ThackerayEnoch/Rhenium)`) without raw HTML/XSS risk.
7. **Item 11 (RBAC Role Hierarchy & Grants)**: User editing must enforce strict numeric role hierarchy `sysadmin > admin > problem_editor > teacher > collaborator > user` (`actorRank >= targetRank`, multi-role takes highest rank), grant `teacher` `user:update` and `admin` `role:assign` via migration `0014` + consolidated DB files, and restrict `role:assign` strictly to `sysadmin` and `admin` (with `admin` managing/assigning only non-`sysadmin`/`admin` roles).
8. **Item 12 (Fixed Initial Password Compose Passthrough)**: Clicking「设置为初始密码」fails with `INITIAL_PASSWORD_MODE_UNAVAILABLE` in Docker Compose because `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` is missing from `deploy/compose.dev.yml` and `deploy/compose.prod.yml`.
9. **Item 14 (PrimeVue Carousel Home Banner)**: `SiteHomeBanner.vue` renders manual prev/next buttons instead of a PrimeVue `Carousel` with navigation arrows disabled.

## What Changes

- **Block 1 (Backend, DB Migration `0014`, Compose & Synced Contracts — Codex Worker)**:
  - Verify and lock down `GET /api/submissions?problem_id=...` with isolated PostgreSQL + router tests (fixing any query/filter bug found).
  - Add `nickname: Option<String>` to `OperationLogDto` and SQL join in `rhenium-monitor`.
  - Widen `site.basic.footer` validation max length from `256` to `512` characters.
  - Implement shared role hierarchy `sysadmin(5) > admin(4) > problem_editor(3) > teacher(2) > collaborator(1) > user(0)` in `rhenium-user`, enforce `actor_rank >= target_rank` in `PUT /api/admin/users/{id}`, restrict `PUT /api/admin/users/{id}/roles` strictly to `sysadmin`/`admin` (`admin` limited to non-`sysadmin`/`admin` roles), add migration `0014_rbac_role_hierarchy_and_grants.sql` + sync `db/seed/001_init_rbac_languages.sql`, `db/DB_init.sql`, `db/schema.sql`, and `scripts/tests/system-config-migration.sh`.
  - Pass `ADMIN_BATCH_FIXED_INITIAL_PASSWORD: ${ADMIN_BATCH_FIXED_INITIAL_PASSWORD:-}` in `deploy/compose.dev.yml` and `deploy/compose.prod.yml` and document commented placeholders in `.env.example` / `.env.prod.example`.
  - Synchronize OpenAPI & TypeScript contracts (`make sync-contracts && make verify-contracts`).
- **Block 2 (Frontend UI Design, Bug Fixes & Browser Verification — Gemini Directly per Owner Instruction)**:
  - Fix `ContestLineupDialog.vue` (`lineupError`) and `ContestForm.vue` (`createdId`) crashes.
  - Ensure `/submissions?problem_id=...` filtering & add PrimeVue Aura + Tailwind problem filter input and active filter tag/clear control on `StatusIndex.vue`.
  - Redesign `ErrorState.vue`, `ProblemSubmission.vue` code modal (`Select`, framed CodeMirror `:tab-size="4"`, toolbar/footer), and `SiteHomeBanner.vue` (PrimeVue `Carousel` with `:showNavigators="false"` and bottom indicator dots).
  - Wire `monitor:manage`-gated error resolve/reopen actions in `DashboardLogs.vue` & `DashboardDiagnostics.vue`, and display actor `nickname` (fallback `username`) in Important Operations.
  - Implement safe Markdown inline link rendering (`[text](url)` with zero `v-html` and strict `safeSiteLink` allowlist) in `HomePage.vue` and live preview in `SettingsBasics.vue`.
  - Mirror exact role hierarchy in `frontend/src/features/admin/access.ts` & `users.ts` (`canUpdate`, `canAssign`, `roleOptions`).

## Impact & Constraints

- **Division of Labor**: Per Owner's explicit instruction (`23357e28`), Block 1 (backend/DB/Compose/contracts) is delegated to a Codex worker, Block 2 (frontend UI design & adjustments) is implemented directly by Gemini, and both blocks undergo independent audit by `GPT6.3`.
- **No Live DB Writes**: No migration or write may run against the Owner's live PostgreSQL instance without explicit authorization; all DB verification runs against isolated temporary PostgreSQL instances.
- **Zero Secrets & Zero Deletion Endpoints**: No password plaintext/Base64 in Git or browser; no user/problem/contest deletion endpoints; no PostgreSQL foreign keys.
