# Design: Part B — Legacy First-Password UI, 5-Min Keepalive with Cookie Max-Age Sync, Isolated Legacy HUSTOJ Login & Strict Login Wall

## 1. Keepalive & Synchronized Cookie `Max-Age` Renewal (Item 17)

### 1.1 Admission-Before-Renewal Ordering & Cookie Guard in `rhenium-auth`
- Today `require_auth_middleware` / `optional_auth_middleware` calls `store.get_and_renew_with_context(&token)` BEFORE `enforce_first_password(&request, &context)`. Because `get_and_renew_with_context` immediately runs `LUA_RENEW`, a restricted session hitting a disallowed route (like `GET /api/auth/keepalive`) below threshold would still extend Redis TTL and `OnlineTokenIndex` score even if rejected with `403`. Furthermore, sliding renewal never re-emits `Set-Cookie`, causing browsers to drop the `Authorization` cookie 60 minutes after login regardless of activity.
- Fix in `backend/crates/rhenium-auth/src/session.rs` & `middleware.rs`:
  1. **Step 1 — Read-Only Authenticate & Authorize (ZERO TTL Write)**:
     - Add `authenticate_with_context(&self, token: &str) -> AppResult<Option<AuthzContext>>` (or `authenticate_and_maybe_renew(&self, token: &str, allow_renew: impl FnOnce(&AuthzContext) -> bool) -> AppResult<Option<RenewedSession>>`):
       - Loads stored session from Redis/InMemory, checks expiry, and runs `authorize_session` (authoritative `session_epoch`, disabled/expired checks, `first_password_required`, and inactive-token cleanup on `AuthTokenExpired`). No TTL/score mutation happens here.
  2. **Step 2 — Restricted-Session Admission Check (BEFORE Renewal)**:
     - Run `enforce_first_password(&request, &context)?` strictly BEFORE any renewal write!
     - Restricted sessions (`first_password_required == true`) are permitted ONLY on `PUT /api/users/me/password/first` (and public `POST /api/auth/logout`). Calls to `GET /api/auth/keepalive` or any business route immediately return HTTP `403 AUTH_FIRST_PASSWORD_REQUIRED` with ZERO `Set-Cookie` and ZERO Redis/InMemory TTL or `OnlineTokenIndex` score extension.
  3. **Step 3 — Conditional Sliding Renewal (Admitted Requests Only)**:
     - Only after Step 2 admits the request, run `LUA_RENEW` (Redis) or InMemory renewal:
       - `LUA_RENEW` checks token existence and `TTL > 0`, returning integer `0` (missing/expired/revoked concurrently → reject with `401 AuthTokenExpired`), `1` (valid, `TTL > renew_threshold_secs`, not renewed), or `2` (valid, `TTL <= renew_threshold_secs`, extended `LoginToken`, matching `LoginUser`, and `OnlineTokenIndex` score to `now + token_ttl_secs`).
     - Expose `SessionStore::config(&self) -> SessionConfig` and shared cookie formatters `build_session_cookie(token, config)` and `build_clear_session_cookie(config)` in `rhenium-auth` (re-exported by `rhenium-user::auth`).
  4. **Step 4 — Response `Set-Cookie` Guard**:
     - Distinguish `TokenSource::Bearer(String)` vs `TokenSource::Cookie(String)` via `extract_token_with_source(headers)` (keeping `extract_token_from_headers` unchanged).
     - After `next.run(request)` returns `response`, append `SET_COOKIE: build_session_cookie(&token, store.config())` ONLY when ALL hold:
       - `renewed == true`;
       - token source is `TokenSource::Cookie` (pure `Bearer` requests NEVER get a middleware-added `Set-Cookie`, while preserving any `Set-Cookie` headers emitted by the handler itself such as `Authorization=; Max-Age=0` on password change);
       - `response.status() != StatusCode::UNAUTHORIZED`;
       - `response.headers().get_all(SET_COOKIE)` contains NO header whose cookie name (trimmed slice before `=`) equals `"Authorization"` case-insensitively — preserving any unrelated `Set-Cookie` headers alongside the newly appended `Authorization` cookie and never clobbering handler-emitted `Authorization=; Max-Age=0` clear cookies.

### 1.2 Authenticated Keepalive Endpoint (`GET /api/auth/keepalive`)
- Mount `GET /api/auth/keepalive` (`operation_id = "auth_keepalive"`) in `routing.rs` under the `authenticated` tier (`require_auth_middleware`), with OpenAPI security `("bearer_auth" = []), ("cookie_auth" = [])`.
- Handler extracts `CurrentUser`, generates 16 bytes from `rand::rngs::OsRng` formatted as 32 lowercase hex characters, and returns HTTP 200 with `Cache-Control: no-store` and `ApiResponse::ok(nonce)`.
- Response contains no tokens, user secrets, or internal state. Because restricted admission runs before renewal, a restricted session calling `GET /api/auth/keepalive` gets `403 AUTH_FIRST_PASSWORD_REQUIRED` with zero TTL renewal and zero `Set-Cookie`.

### 1.3 Frontend 5-Minute Keepalive Controller
- Add `frontend/src/features/auth/keepalive.ts` bound to each app's isolated `AuthSession` and app-scoped `ApiClient`, wired in `createRheniumApp` and disposed via `app.onUnmount`.
- Active ONLY while `auth.state.status === 'authenticated'` (stops immediately on `anonymous`, `first-password`, `error`, or unmount).
- Polls `GET /api/auth/keepalive` every `KEEPALIVE_INTERVAL_MS = 5 * 60 * 1000` ms (`300_000` ms) with single-flight protection, plus `document` `visibilitychange` catch-up when becoming visible after `>= 5` minutes elapsed.
- Silent on HTTP `200` and transient network/`5xx` errors. `GET /api/auth/keepalive` is NOT in the public-auth exclusion list, so `401` and `403 AUTH_FIRST_PASSWORD_REQUIRED` are handled uniformly by the app's auth guard middleware (§4.1).

## 2. Isolated Removable Legacy HUSTOJ Login, Binding & `auth.policy` (Item 18 / Q6)

### 2.1 `auth.policy` Schema, Migration `0013`, `system-config-migration.sh` & `Block-A1-独审-01`
- Extend `AuthPolicy` and `RegistrationPolicy` with `#[serde(default)] pub allow_legacy_login: bool` (default `false`):
  - `GET /api/auth/registration-policy` (`Cache-Control: no-store`, unauthenticated) returns `{ allow_register, require_student_no, allow_legacy_login }`. Missing `allow_legacy_login` defaults fail-closed to `false`; malformed non-boolean returns `503 ServiceUnavailable`.
  - `PUT /api/admin/system-configs/auth.policy` retains `#[serde(deny_unknown_fields)]`: rejects unknown fields or non-boolean `allow_legacy_login` with `400 ValidationFailed`, while accepting legacy payloads omitting `allow_legacy_login` as `false`.
- Add idempotent migration `db/migrations/0013_add_allow_legacy_login_policy.sql` (single `DO` block, no outer transaction commit):
  1. Checks existing `system_config` row `'auth.policy'`: if present and `jsonb_typeof(value) <> 'object'`, raises an explicit exception rather than corrupting non-object JSONB.
  2. When `jsonb_typeof(value) = 'object' AND NOT (value ? 'allow_legacy_login')`, updates ONLY `value = value || '{"allow_legacy_login": false}'::jsonb` (preserving existing `allow_register`, `require_student_no`, `description`, `is_public`, `updated_by`, `updated_at`, and `revision`) and bumps `cache_epoch('config_public', 0)` ONLY when a row changed (zero writes on repeat run or when `allow_legacy_login` is already present, including `true`).
  3. Creates the isolated removable binding table `legacy_hustoj_user_binding` (strictly WITHOUT foreign keys per `AGENTS.md:14` and `docs/standards/database-and-api.md:5`; referential integrity is enforced atomically in application transactions):
     ```sql
     CREATE TABLE IF NOT EXISTS legacy_hustoj_user_binding (
         legacy_user_id VARCHAR(64) PRIMARY KEY,
         user_id        BIGINT      NOT NULL UNIQUE,
         bound_source   VARCHAR(32) NOT NULL,
         created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
     );
     ```
- Update `db/legacy-migration/migrate_mysql_to_pg.py`:
  - Before any destructive operation (including `--truncate-target` / `TRUNCATE`), check `to_regclass('public.legacy_hustoj_user_binding')`: if the table is absent (pre-0013 DB) or has `0` rows (fresh 0013 DB), continue cleanly; if it exists and has `> 0` rows, abort BEFORE modifying or truncating any table so existing bindings can never become orphaned or mismatched.
- Update `scripts/tests/system-config-migration.sh`:
  - Update the `adopted` fixture expectation to construct expected rows from the saved baseline plus ONLY `"allow_legacy_login": false` added to `auth.policy.value`, asserting all original flags, metadata (`description`, `is_public`, `updated_by`, `updated_at`), `home.banners`, and `unrelated.custom` remain byte-for-byte intact;
  - Add test cases for already-enabled `allow_legacy_login: true` preservation, repeat-run zero writes, non-object `auth.policy` rejection without corruption, no-FK check on `legacy_hustoj_user_binding`, reversible rollback + re-upgrade preserving a non-empty `legacy_hustoj_user_binding` fixture row-for-row with zero duplicate accounts/roles and `allow_legacy_login = false`, and fresh-DB `cache_epoch` verification (`config_public = 3`, `languages_global = 3`) across `migrations`, `DB_init.sql`, and `db/schema.sql`.
- Sync `db/seed/001_init_rbac_languages.sql` (`auth.policy` includes `"allow_legacy_login": false`), regenerate `db/DB_init.sql` via `bash scripts/tests/system-config-migration.sh --emit-init > db/DB_init.sql`, register `0013` in `backend/apps/rhenium-api/tests/live_e2e.rs`, and update `db/schema.sql` (`0001 - 0013`, `auth.policy` default with `allow_legacy_login: false`, `legacy_hustoj_user_binding` DDL, and fresh-DB `cache_epoch` defaults `config_public = 3` and `languages_global = 3` — closing P2 `Block-A1-独审-01` upon real PG parity verification).

### 2.2 Verifiable Legacy Identity Binding & On-Demand MySQL Migration (`legacy_hustoj`)
- All legacy HUSTOJ code lives in isolated removable `backend/crates/rhenium-user/src/legacy_hustoj/{mod.rs, session_file.rs, mysql_migrator.rs, tests.rs}` plus thin API wiring `backend/apps/rhenium-api/src/legacy_hustoj.rs`.
  - **Authoritative Ownership Rule (Zero Bare-Username Takeover & Application-Enforced Integrity)**:
    - `legacy_hustoj_user_binding` is the SOLE authoritative ownership link between a normalized HUSTOJ `legacy_user_id` and a Rhenium `user_account.id`. Because the schema forbids foreign keys, `legacy_hustoj` writes `user_account`, `user_statistics`, `user_role`, and `legacy_hustoj_user_binding` in one atomic transaction (any error rolls back all rows, leaving zero orphan bindings), and on lookup resolves via `INNER JOIN user_account` (if a binding's target `user_id` is missing, reject cleanly with `401 AuthInvalidCredentials` and never create/rebind a replacement).
    - Bare `user_account.username` matching is **NEVER** used to attach a HUSTOJ session to an unbound Rhenium account (whether natively registered or created by an admin).
    - **Without `HUSTOJ_LEGACY_MYSQL_URL`**: legacy login serves ONLY accounts already present in `legacy_hustoj_user_binding` (e.g., previously migrated on-demand or explicitly bound by offline migration/ops backfill). Unbound usernames are rejected with `401 AuthInvalidCredentials` without modifying any existing account.
    - **With `HUSTOJ_LEGACY_MYSQL_URL` configured** (`sqlx::MySqlPool` via locked `sqlx-mysql 0.9.1`, `connect_lazy`, redacted `Debug`, behind `trait LegacyUserSource`):
      - If `legacy_hustoj_user_binding` already maps `legacy_user_id -> user_id`, Rhenium PG (`user_account.is_disabled`, `user_account.expire_at`) is authoritative and MySQL is NOT re-queried on subsequent logins (allowing MySQL to be retired cleanly after migration).
      - If NO binding exists, query MySQL `SELECT user_id, password, nick, email, reg_time, school, defunct FROM users WHERE user_id = ? LIMIT 1`:
        - MySQL unreachable/query error → log without secrets, return `503 ServiceUnavailable`, with zero account/statistics/role/binding/cache-epoch writes (while still recording a failed `login_log` entry).
        - Not found → `401 AuthInvalidCredentials`, zero account/statistics/role/binding/cache-epoch writes (recording failed `login_log`).
        - `defunct` equals `'Y'` (case-insensitive) → `403 AuthAccountLocked`, zero account/statistics/role/binding/cache-epoch writes (authoritative before first migration; recording failed `login_log`).
        - Blank `password` → `401 AuthInvalidCredentials`, zero account/statistics/role/binding/cache-epoch writes (recording failed `login_log`).
        - Computed `expire_at = reg_time + 4 years` (or `now + 4 years` if `reg_time` is null): if `expire_at <= now`, reject with `403 AuthAccountLocked`, zero account/statistics/role/binding/cache-epoch writes (expired legacy accounts are NOT inserted into PG; recording failed `login_log`).
    - **Atomic Migration Transaction with Concurrency & Unique-Conflict Recovery**:
      - Inside one PG transaction, attempt to insert `user_account` (`username = normalized_legacy_user_id`, `password_hash` keeping recognized `{argon2}`/`$argon2`/`{bcrypt}`/`$2a$`/`$2b$`/`$2y$`/`{md5}` prefixes or prefixing `"{md5}"`, sanitized `nickname`, normalized `email`, `student_no = username` if `<= 32`, `profile = {"school": ...}`, `password_initialized = FALSE`, `must_change_initial_password = FALSE`, `is_disabled = FALSE`, `expire_at`), using PostgreSQL `SAVEPOINT` retry loops around the insert:
        - On `uk_user_account_email` unique violation (including concurrent migrations of different usernames sharing the same legacy email!): rollback to savepoint, record the conflicting email in `profile.legacy_duplicate_email`, set `email = NULL`, and retry.
        - On `uk_user_account_student_no` unique violation (including concurrent migrations sharing a conflicting student_no!): rollback to savepoint, set `student_no = NULL`, and retry.
      - On `uk_user_account_username` or `legacy_hustoj_user_binding_pkey` unique violation: roll back the entire insert transaction, then query `legacy_hustoj_user_binding` for `legacy_user_id`:
        - If a binding row now exists (concurrent **same-origin** legacy login committed first) → cleanly reuse that bound `user_id` (guaranteeing one account/statistics/role set);
        - If NO binding row exists (existing or concurrently committed **native register / admin account** owns that `username`) → reject with `409 UserAlreadyExists` (`"该用户名已被本地账号占用，请联系管理员处理"`) with ZERO modification and ZERO mis-association!
      - On insert success: atomically insert `user_statistics`, assign enabled `user` role, insert `legacy_hustoj_user_binding(legacy_user_id, new_user_id, 'mysql_on_demand')`, and `bump_cache_epoch("user_create", 0)`.

### 2.3 Authoritative Session File Verification, PHP Parser & Security Boundary (`PLAN57-PB-独审-03`)
- **Trust Boundary**:
  - Where a trusted signed session-introspection API exists on the legacy system, it is preferred. Because legacy HUSTOJ is a co-located PHP application without a signed introspection endpoint, this file-bridge adapter operates ONLY under an explicit trust boundary: `HUSTOJ_SESSION_DIR` MUST be a dedicated host PHP session directory mounted **read-only** into `rhenium-api`, written exclusively by the trusted HUSTOJ PHP runtime.
  - Because PHP garbage collection is probabilistic, file presence alone is NOT proof of a live session. Add env-only `HUSTOJ_SESSION_MAX_AGE_SECS` (default `1440`, validated `1..=86400`, rejected in TOML): reject any session file whose `mtime` is older than `now - max_age` or more than `60s` in the future, or whose size is `0` bytes or `> 65_536` bytes.
- **Safe File Access & Complete Top-Level PHP `php` Serializer Parser**:
  - Extract `PHPSESSID` strictly from HTTP `Cookie` header; validate length `20..=50` bytes and ASCII `[a-zA-Z0-9,-]` only.
  - Open `<HUSTOJ_SESSION_DIR>/sess_<PHPSESSID>` on a blocking task with `O_NOFOLLOW` (Unix) + metadata check confirming regular file (rejecting symlinks, directories, FIFOs, missing/empty/oversized/expired files).
  - Parse the ENTIRE session file from byte `0` to `EOF` using a strict recursive-descent parser for PHP's `session.serialize_handler = php` format (`<key>|<serialized_value>` repeated to EOF):
    - Supports `N;`, `b:[01];`, `i:<int>;`, `d:<float>;`, `s:<byte_len>:"<exact_byte_len_bytes>";`, and bounded arrays `a:<count>:{...}` (nesting depth `<= 16`, element count bounded).
    - Rejects unsupported formats (`php_serialize` starting with `a:` without top-level `|`, `php_binary`, objects `O:`/`C:`, references `R:`/`r:`, truncated strings, invalid UTF-8 in key/identity, or trailing unparsed bytes).
    - Because strings consume exact `<byte_len>` bytes, a string value containing `;UJNOJ_user_id|s:5:"admin";` CANNOT forge a top-level key.
    - Enforce identity validity & uniqueness: top-level key `UJNOJ_user_id` MUST appear **exactly once** with a non-empty string value (0 occurrences, duplicate occurrences, `N;`, non-string, or whitespace-only `""` indicating logged-out/cleared session → reject with `401 AuthInvalidCredentials`, zero account creation, zero session issuance).
- **Cookie Scope, HTTPS, Same-Origin & CSRF Assessment (`docs/standards/security-and-testing.md:6`)**:
  - **Cookie Scope & HTTPS**: Legacy HUSTOJ and Rhenium MUST share the same origin (or reverse-proxy path split on the same host) so the browser attaches `Cookie: PHPSESSID=...` with `credentials: 'include'`. Production MUST terminate TLS over HTTPS with `AUTH_SESSION_COOKIE_SECURE=true` (`Secure` on Rhenium's `Authorization` cookie).
  - **Login-CSRF Protection**: Because `PHPSESSID` is an ambient cookie, `POST /api/auth/login/legacy` MUST require `Content-Type: application/json` (accepting `{}` empty JSON object body — blocking simple cross-site HTML `<form>` POSTs via CORS preflight) AND explicitly inspect Fetch Metadata / `Origin`: reject `Sec-Fetch-Site: cross-site` with `403 PermForbidden`, and when `Origin` is present and not matching configured same-origin / `cors_allowed_origins` (with wildcard `*` never allowed with credentials), reject with `403 PermForbidden`.
- **Full Admission Pipeline (`POST /api/auth/login/legacy`)**:
  1. Policy check (`auth.policy.allow_legacy_login == true`; `false` → `403 PermForbidden`, unreadable → `503 ServiceUnavailable`) BEFORE disk/MySQL;
  2. CSRF/same-origin header check (`Sec-Fetch-Site: cross-site` → `403 PermForbidden`) + `LoginGuard::check_ip_rate_limit` (`429`) BEFORE disk/MySQL;
  3. Require configured readable `HUSTOJ_SESSION_DIR` (else `503 ServiceUnavailable`);
  4. Validate `PHPSESSID`, open non-symlink regular file, check freshness (`HUSTOJ_SESSION_MAX_AGE_SECS`) & size, parse complete PHP top-level session & unique `UJNOJ_user_id` (any failure → `401 AuthInvalidCredentials`);
  5. Check `LoginGuard::ensure_account_not_locked(&username)` (`403 AuthAccountLocked`);
  6. Resolve authoritative `legacy_hustoj_user_binding` (or atomic MySQL migration if configured & absent);
  7. Reuse shared post-auth login pipeline (live `user_ip_strategy` `403 AuthIpBlocked`, `FOR UPDATE` `is_disabled` / `expire_at <= now` `403 AuthAccountLocked`, roles/perms + `user_session` epoch, single-login issuance + post-issue epoch race check, `clear_login_failures`, `login_log` on EVERY outcome, HTTP 200 pure `HttpOnly` `Set-Cookie` + `ApiResponse<LoginUserDto>`).
- **Deploy Files (`PLAN57-PB-独审-06`)**:
  - Update actual API Compose files `deploy/compose.dev.yml` and `deploy/compose.prod.yml` to pass optional empty-default env vars (`HUSTOJ_SESSION_DIR: ${HUSTOJ_SESSION_DIR:-}`, `HUSTOJ_SESSION_MAX_AGE_SECS: ${HUSTOJ_SESSION_MAX_AGE_SECS:-1440}`, `HUSTOJ_LEGACY_MYSQL_URL: ${HUSTOJ_LEGACY_MYSQL_URL:-}`) with **ZERO default volume mounts**.
  - Add optional example override `deploy/compose.legacy-hustoj.example.yml` documenting the explicit opt-in read-only mount (`${HUSTOJ_HOST_SESSION_DIR:-/var/lib/php/sessions}:${HUSTOJ_SESSION_DIR:-/var/lib/php/sessions}:ro`) and document commented vars in `.env.example` & `.env.prod.example`.
- **Host Interoperability Gate**: `allow_legacy_login` defaults to `false` and MUST remain disabled in production until host-level interoperability (PHP `session.serialize_handler = php`, `session.gc_maxlifetime`, read-only dir permissions, HTTPS/same-origin cookie scope, and live MySQL check if used) is independently verified on the target host. Synthetic fixtures do NOT substitute for host verification.
- **Post-Migration Removal Checklist (Q6)**: Delete `backend/crates/rhenium-user/src/legacy_hustoj/`, `backend/apps/rhenium-api/src/legacy_hustoj.rs`, `/login/legacy` route & OpenAPI path, `sqlx/mysql` feature, `deploy/compose.legacy-hustoj.example.yml`, frontend legacy login button, and optionally drop `legacy_hustoj_user_binding` & retire `allow_legacy_login` in a follow-up migration.

## 3. Legacy-Style First-Login Password Page (Item 16)

- Rewrite `frontend/src/themes/classic/pages/auth/ChangePasswordPage.vue` to mirror legacy `Distributed-OnlineJudge-Vue-main/src/auth/views/ChangePassword.vue`:
  - Centered `max-w-md` card (`bg-surface-50 dark:bg-surface-900 p-6 rounded-lg shadow-md`), title `Rhenium 账户密码修改`.
  - Strictly 2 fields (`InputGroup` + `InputGroupAddon`): `pi-key` + `<Password placeholder="新密码（8-64位，含字母和数字）" :feedback="false" toggleMask class="w-full" />` and `pi-check-circle` + `<Password placeholder="确认新密码" :feedback="false" toggleMask class="w-full" />`, with inline `<small class="text-red-500">` validation errors matching Rhenium strong-password rules.
  - Full-width primary button `修改密码` (`class="w-full p-button-primary"`), removing the legacy-mismatched 3-field (`228.5px` / `severity="warning"`) branch.
  - Retain a subtle secondary「退出登录」text button ONLY when `auth.state.status === 'first-password'` (restricted session escape hatch).
- Routing:
  - Keep canonical `/change-password` and add redirects `/app/auth/password` → `/change-password` and `/auth/password` → `/change-password`.
  - Redirect already-initialized authenticated users (`password_initialized !== false`) visiting `/change-password` to `/users/${auth.state.user.id}?tab=security`.
  - After normal or legacy login: if `auth.state.status === 'first-password'` OR `auth.state.user?.password_initialized === false`, route to `/change-password` (preserving safe `redirect`); otherwise route to `safeReturnPath(route.query.redirect) ?? '/'`.
  - After `firstPassword` succeeds: restricted sessions redirect to `/login?passwordChanged=1`; unrestricted uninitialized sessions stay active and redirect to `safeReturnPath(route.query.redirect) ?? '/'` with `密码修改成功！` toast.

## 4. Strict Non-Anonymous Mode & App-Isolated Global `401` Wall (Item 20 / `PLAN57-PB-独审-04`)

### 4.1 App-Isolated `ApiClient`, Separated Consumption vs Mutation Guard & Unified Error Handling
- **App-Scoped Isolation (Zero Global Singleton Middleware Mutation & Zero Unguarded Page Fallback)**:
  - In `frontend/src/api/client.ts`: export `type ApiClient`, `apiClientKey: InjectionKey<ApiClient>`, `createApiClient(options)`, and `useApiClient()` (returning `inject(apiClientKey, apiClient)` captured synchronously in `setup()`). Never register mutable app-level middleware on the module-level fallback `apiClient`.
  - In `createRheniumApp(history, apiOrOptions)`: construct a fresh app-owned `client = createApiClient()`, provide `client` via `apiClientKey`, construct `createAuthApi(client)` (unless a custom test `AuthApi` is injected), wire `createKeepalive(auth, client)`, and attach `attachAuthGuardMiddleware(client, { auth, router, notify, isAlive })` strictly to that app's `client` (cleaned up on `app.onUnmount` with `alive = false` and `auth.dispose()`).
  - Every protected API call chain used by live pages inside `createRheniumApp` MUST receive the app-owned `ApiClient` (captured via `useApiClient()` in `setup()` or passed from `createRheniumApp`), covering ALL 15 feature API modules: `features/auth/api.ts` (incl. `keepalive`), `features/policy/queries.ts`, `features/site/sitePresentation.ts`, `features/portal/api.ts`, `features/problems/api.ts`, `features/contests/api.ts`, `features/submissions/api.ts`, `features/issues/api.ts`, and `features/admin/{api,contestApi,monitorApi,noticesApi,problemApi,bulkUserResult,systemSettings/api}.ts`. No live page may fall back to the unguarded module singleton, so two simultaneously mounted apps (`appA`, `appB`) making real business requests remain 100% isolated.
- **Separated Response Consumption vs Active-Generation State Mutation (`PLAN57-PB-独审-04`)**:
  - `createAuthSession` maintains a monotonic `generation` counter incremented on every `login`, `legacyLogin`, `invalidateSession`, `logout`, `changePassword`, restricted `firstPassword`, and `dispose`, plus `isInitializing()`.
  - `attachAuthGuardMiddleware` records `{ generation: auth.generation(), isBootProbe: auth.isInitializing() && pathname === '/api/users/me' }` in `onRequest` (keyed by `WeakMap<Request, RequestMeta>`).
  - Exclude ONLY public auth paths: `POST /api/auth/login`, `POST /api/auth/login/legacy`, `POST /api/auth/register`, `POST /api/auth/logout`, `GET /api/auth/registration-policy`. **`GET /api/auth/keepalive` is NEVER excluded.**
  - Defer `meta.isBootProbe` (`/api/users/me` during `auth.initialize()`) completely to `auth.initialize()` and `router.beforeEach`, preserving cold-start deep-link `?redirect=<deep-link>`.
  - Separate **suppressing duplicate/stale page error handling** from **mutating active app state**:
    - On any managed HTTP `401` (not excluded, not `isBootProbe`):
      1. **ALWAYS** mark `handledAuthResponses.add(response)` (whether active generation, second concurrent `401` arriving AFTER the first `401` bumped `generation`, delayed stale `401` after re-login, or response after app unmount) so `unwrap()` sets `ApiError.authHandled = true` and page `catch` blocks NEVER emit duplicate or stale toasts!
      2. **ONLY IF** `isAlive()` AND `meta.generation === auth.generation()` (the still-active generation): invalidate session (bumping `generation`), stop keepalive, trigger ONE `router.replace({ path: '/login', query: safeRedirect })` (if not on a `guestOnly` route), and emit ONE warn toast (`登录状态已失效，请重新登录`) when transitioning out of `authenticated`/`first-password`. Stale/subsequent/unmounted `401` responses mutate ZERO state, perform ZERO navigation, and emit ZERO toasts.
    - On any managed HTTP `403`:
      1. Inspect `const body = await response.clone().json().catch(() => null)` (never consuming the original body).
      2. If `body?.code === 'AUTH_FIRST_PASSWORD_REQUIRED'`: **ALWAYS** mark `handledAuthResponses.add(response)` so stale/unmounted/duplicate `403`s never trigger page error toasts; THEN **re-check `isAlive()` AND `meta.generation === auth.generation()` AFTER the `await`** — ONLY if still alive and still matching generation may the middleware transition `auth` to `first-password` and navigate once to `ChangePassword` (if not already there).
- **Unified Page Catch & Toast Suppression**:
  - Extend `ApiError` (`frontend/src/api/errors.ts`) with `readonly authHandled: boolean` populated by `unwrap()` from `handledAuthResponses.has(response)`.
  - Update centralized error consumers (`features/admin/requests.ts`, `features/portal/profile.ts`, `features/submissions/detail.ts`, `features/contests/resource.ts`, `features/auth/forms.ts`, and page catch blocks that notify on `ApiError`) to suppress `notify.error(...)` and redundant `router.replace('/login')` when `error instanceof ApiError && error.authHandled`. Result: even when Request 2's `401` resolves *after* Request 1 has already invalidated the session and bumped `generation`, real `unwrap()` + page `catch` produce **exactly 1 navigation** and **at most 1 expiry toast** total.

### 4.2 Route Registry, TopBar & Policy Visibility
- Mark all non-guest routes in `frontend/src/themes/classic/registry.ts` with `requiresAuth: true`.
- Remove anonymous Login/Register links from `AppTopBar.vue`.
- `LoginPage.vue`: read `useRegistrationPolicy()`; fail-closed render 「注册新账户」 ONLY when `allow_register === true` and 「通过旧系统登录」 ONLY when `allow_legacy_login === true`; dynamically update `?` announcement copy.
- `RegisterPage.vue`: render closed state + `返回登录` without an active submit form when `allow_register === false`.
- Admin System Settings (`features/admin/systemSettings/values.ts`): add `{ field: 'allow_legacy_login', label: '允许通过旧系统登录', defaultValue: false }` to `registrationFlags`.

## 5. Compatibility, Cutover, Controlled Rollback & Verification Plan

- **Rolling Upgrade & Cutover**:
  - Block B1 (`0013` + Backend + Contracts) is backward-compatible with pre-Part-B frontends: `allow_legacy_login` defaults to `false`, `GET /api/auth/registration-policy` preserves existing keys while adding `allow_legacy_login: false`, and Cookie `Set-Cookie` renewal is transparent to existing browsers.
  - Apply `0013` and deploy Block B1 before or together with Block B2. Keep `allow_legacy_login = false` until host-level HUSTOJ interoperability is explicitly verified.
- **Reversible Rollback vs Permanent Post-Migration Disposal (`PLAN57-PB-独审-05`, `07`)**:
  - **Recommended Operational Rollback**: Set `auth.policy.allow_legacy_login = false` in Admin Settings (instant across all instances, zero schema surgery, preserves `legacy_hustoj_user_binding`, safe future re-upgrade).
  - **Reversible Pre-Part-B Code Rollback** (if rolling back backend code to a version whose `PUT /api/admin/system-configs/auth.policy` rejects `allow_legacy_login`): execute a single atomic compensation SQL transaction that removes `'allow_legacy_login'` from `system_config('auth.policy')`, increments `system_config.revision` and `cache_epoch('config_public', 0)`, and deletes `schema_migrations` row `version = 13`, while **PRESERVING `legacy_hustoj_user_binding` and all existing binding rows**. Re-upgrading later cleanly re-applies `0013` (`CREATE TABLE IF NOT EXISTS`), restoring `allow_legacy_login: false` with row-for-row identical bindings, zero duplicate accounts/roles, and zero bare-username guessing.
  - **Permanent Post-Migration Disposal (Separate Irreversible Human-Approved Action)**: Dropping `legacy_hustoj_user_binding` is strictly excluded from reversible rollback and requires a separate explicit Owner-approved data disposal step ONLY after legacy login is permanently retired.
- **Separated Human Gates**:
  - Gate `B0.0` (before Block B1): Owner explicitly reviews & approves this `PLAN_APPROVED` OpenSpec package (acknowledging risks: optional host PHP session file bridge & lazy MySQL migration when `allow_legacy_login = true`, strict binding ownership rule rejecting bare-username takeover, and runtime `401` forced redirects).
  - Pre-Release / Push Gate (after B1 & B2 `FINAL_APPROVED` and OpenSpec archive): separate Owner approval before `git push` or production rollout.
- **Honest Verification Boundaries**:
  - Block B1 runs full `scripts/tests/system-config-migration.sh` (not just `--emit-init`), real PostgreSQL 18.3 & Redis 7.4.12 tests covering every closure condition of `01`, `02`, `03` (synthetic fixtures), `05`, and `06` (Compose offline renders). Live host HUSTOJ `/var/lib/php/sessions` & live HUSTOJ MariaDB/MySQL remain `NOT RUN / UNVERIFIED` until verified on the target host.
  - Block B2 runs Vitest (including dual-app isolation, stale-generation 401/403, unmount cleanup, cold-start deep-link redirect, concurrent 401 + keepalive single redirect & single toast, legacy `ChangePasswordPage`, policy-gated `LoginPage`/`RegisterPage`, Admin `allow_legacy_login` toggle) and Headless Chromium (`390×844` & `1440×900` Light/Dark). Baseline `App.test.ts:128,152` and 27 generic Playwright E2E failures remain explicitly reported out of scope.
