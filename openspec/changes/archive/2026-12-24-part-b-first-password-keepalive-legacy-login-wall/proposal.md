# Change: Part B — Legacy First-Password UI, 5-Min Keepalive with Cookie Max-Age Sync, Isolated Legacy HUSTOJ Login & Strict Login Wall

## Why

Four authentication and session gaps degrade daily usability and migration readiness in Rhenium: (1) `/change-password` still renders a 3-field fallback layout instead of the focused legacy 2-field first-password screen; (2) sliding Redis TTL renewal never re-emits `Set-Cookie`, forcing browser logouts after 60 minutes even during active use; (3) migrating cohorts lack an admin-gated, removable HUSTOJ `PHPSESSID` login & MySQL migration path with verifiable identity binding, while `LoginPage` still shows Register when `allow_register` is closed; and (4) runtime `401` responses leave stale pages mounted without forcing navigation to `/login`, while `AppTopBar` still renders anonymous Login/Register entries. We also close P2 `Block-A1-独审-01` (`db/schema.sql` `languages_global` epoch `2 → 3`).

## What Changes

- **Item 17 — Keepalive Endpoint & Synchronized Cookie Renewal**:
  - Split `rhenium-auth` middleware admission from renewal so restricted sessions (`first_password_required = true`) are rejected BEFORE any Redis/InMemory TTL write (`without renewing`), and only admitted Cookie-authenticated renewals re-emit `Set-Cookie: Authorization=<token>` with full `Max-Age` (preserving unrelated `Set-Cookie` headers, never clobbering handler `Authorization=` clear cookies or `401`, and never adding middleware `Set-Cookie` to Bearer requests).
  - Add authenticated `GET /api/auth/keepalive` (`Cache-Control: no-store`) returning a fresh 32-hex CSPRNG random string (`ApiResponse<String>`).
  - Add an app-scoped single-flight 5-minute frontend keepalive loop active only while `auth.state.status === 'authenticated'` (plus visibility catch-up), disposed on unmount.
- **Item 18 (Q6) — Isolated Removable Legacy HUSTOJ Login, Authoritative Binding & Policy Visibility**:
  - Extend `auth.policy` & `GET /api/auth/registration-policy` with `allow_legacy_login: bool` (default `false`) via idempotent migration `0013_add_allow_legacy_login_policy.sql` (adding `allow_legacy_login: false` safely on JSON object rows and creating the isolated `legacy_hustoj_user_binding` table), syncing `db/seed/001_init_rbac_languages.sql`, `db/DB_init.sql`, `db/schema.sql` (`config_public = 3`, `languages_global = 3`), and `scripts/tests/system-config-migration.sh`.
  - Add an isolated removable `legacy_hustoj` module (`POST /api/auth/login/legacy`) with full top-level PHP `php` session serializer parsing, freshness (`HUSTOJ_SESSION_MAX_AGE_SECS`) & logout/uniqueness checks, CSRF/Same-Origin guards, authoritative `legacy_hustoj_user_binding` ownership (preventing bare-username takeover), `SAVEPOINT`-protected unique email/student_no fallback, and optional lazy-connected redacted `HUSTOJ_LEGACY_MYSQL_URL`.
  - Expose `允许通过旧系统登录` toggle in Admin `auth.policy` settings; fail-closed hide disabled buttons on `LoginPage.vue` and render closed state on `RegisterPage.vue`.
- **Item 16 — Legacy-Style First-Login Password Page**:
  - Align `ChangePasswordPage.vue` to the centered 2-field legacy `ChangePassword.vue` card, add `/app/auth/password` & `/auth/password` redirects, route uninitialized logins (`password_initialized === false`) to `/change-password`, redirect initialized users to `/users/{id}?tab=security`, and retain logout for restricted sessions.
- **Item 20 — Strict Non-Anonymous Mode & App-Isolated Global `401` Redirect**:
  - Mark every non-guest route `requiresAuth: true`, remove anonymous Login/Register links from `AppTopBar.vue`, and wire per-app `ApiClient` instances with session-generation-guarded `401`/`403` handling and unified `ApiError.authHandled` toast consumption across page catch blocks.

## Impact

- Affected specs (6): `auth-session`, `user-auth-lifecycle`, `system-configuration`, `classic-system-settings`, `service-configuration`, `database-migrations`.
- OpenAPI contract grows from `96` paths / `117` operations to `98` paths / `119` operations (`GET /api/auth/keepalive`, `POST /api/auth/login/legacy`) and adds `allow_legacy_login` to `RegistrationPolicy`.
- Affected areas: `db/` (`0013`, seed, `DB_init.sql`, `schema.sql`), `scripts/tests/system-config-migration.sh`, `backend/crates/{rhenium-auth,rhenium-user}`, `backend/apps/rhenium-api`, `deploy/{compose.dev.yml,compose.prod.yml,compose.legacy-hustoj.example.yml}`, `.env.example`, `.env.prod.example`, `frontend/src/{api,app,features,themes/classic}`, `contracts/openapi.json`, `frontend/src/api/generated/schema.d.ts`.
