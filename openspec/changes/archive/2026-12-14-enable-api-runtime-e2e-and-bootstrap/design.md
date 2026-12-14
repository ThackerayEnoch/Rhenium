# Design: `rhenium-api` Live Runtime Integration, Initial SysAdmin Bootstrap & Frontend Client

## D1. Env-Only Bootstrap Admin Configuration (`rhenium-infra`)

- Add `BootstrapAdminConfig` in `backend/crates/rhenium-infra/src/config.rs`:
  ```rust
  #[derive(Clone, PartialEq, Eq)]
  pub struct BootstrapAdminConfig {
      pub username: String,
      pub password: String,
  }
  ```
- Implement `std::fmt::Debug` manually on `BootstrapAdminConfig` to print `password: "[REDACTED]"` so tracing/error output never leaks the bootstrap password.
- Add `pub bootstrap_admin: Option<BootstrapAdminConfig>` to `ApiConfig`.
- **Loading rules** (environment-only; never present in `ApiFileConfig` or `JudgerFileConfig` so TOML `deny_unknown_fields` continues rejecting secrets):
  - Read `RHENIUM_BOOTSTRAP_ADMIN_USERNAME` and `RHENIUM_BOOTSTRAP_ADMIN_PASSWORD` from the `lookup` closure.
  - Both absent (`None`, `None`) -> `Ok(None)`.
  - Only one present, or either trimmed value is empty -> fail fast with `AppError::internal("bootstrap admin configuration requires both non-empty username and password")`.
  - Both present and non-empty -> `Ok(Some(BootstrapAdminConfig { username: raw_username.trim().to_owned(), password: raw_password }))` (do not trim password whitespace arbitrarily, only reject empty/all-whitespace).
- Document commented placeholders in `.env.example` without putting credentials in `config/api.example.toml`.

## D2. Idempotent Initial SysAdmin Bootstrap (`rhenium-user`)

- Add `backend/crates/rhenium-user/src/bootstrap.rs` and export `pub use bootstrap::{bootstrap_sysadmin, BootstrapAdminOutcome};` from `rhenium-user/src/lib.rs`.
- Signature:
  ```rust
  pub enum BootstrapAdminOutcome {
      Created { user_id: UserId, username: String },
      SkippedExistingSysadmin,
  }

  pub async fn bootstrap_sysadmin(
      pool: &PgPool,
      password_policy: PasswordPolicyConfig,
      raw_username: &str,
      raw_password: &str,
  ) -> AppResult<BootstrapAdminOutcome>
  ```
- **Execution flow**:
  1. Validate & normalize `username` using `crate::auth::normalize_and_validate_username(raw_username)?`.
  2. Validate password using `rhenium_auth::validate_strong_password_with_policy(raw_password, password_policy)?` and `crate::shared::reject_reserved_password(raw_password)?`.
  3. Fast-path read before Argon2 hashing? Even simpler and safer: check whether any active `sysadmin` already exists before hashing, OR compute Argon2 hash only when no active `sysadmin` is seen, then re-verify inside the serialized transaction:
     - Query `SELECT EXISTS(SELECT 1 FROM user_account ua JOIN user_role ur ON ur.user_id = ua.id JOIN role r ON r.id = ur.role_id WHERE r.code = $1 AND ua.is_disabled = FALSE AND (ua.expire_at IS NULL OR ua.expire_at > NOW()))` -> if `true`, return `Ok(BootstrapAdminOutcome::SkippedExistingSysadmin)` immediately (avoids unnecessary Argon2 work on restarts).
  4. Hash password outside any transaction via `rhenium_auth::hash_password(raw_password.to_owned()).await?`.
  5. Inside `in_transaction(pool, ...)`:
     - Call `crate::shared::lock_sysadmin_role(transaction).await?` (acquires `SELECT id FROM role WHERE code = 'sysadmin' FOR UPDATE`, preventing concurrent API replicas from racing).
     - Call `crate::shared::active_sysadmins(transaction).await?`; if `!active.is_empty()`, return `Ok(BootstrapAdminOutcome::SkippedExistingSysadmin)`.
     - Check whether `username` already exists in `user_account` (`SELECT id FROM user_account WHERE username = $1 FOR UPDATE`): if `Some(_)`, return `Err(AppError::biz(ErrorCode::UserAlreadyExists, "引导管理员用户名已被占用，请更换或手动授予权限"))` — **never silently elevate an existing non-sysadmin or disabled account**.
     - Insert into `user_account (username, password_hash, nickname, password_initialized, is_disabled)` with `nickname = "SysAdmin"`, `password_initialized = TRUE`, `is_disabled = FALSE`, returning `id`.
     - Insert `user_statistics (user_id)` with `ON CONFLICT (user_id) DO NOTHING`.
     - Insert `user_role (user_id, role_id)` using the `sysadmin` role (`r.code = 'sysadmin' AND r.is_enabled = TRUE`), verifying `rows_affected() == 1`.
     - Commit and return `Ok(BootstrapAdminOutcome::Created { user_id, username })`.
- Note: Validation occurs even when `SkippedExistingSysadmin`? Better: validate credentials first so misconfigured bootstrap env vars are caught early rather than silently ignored, OR validate only if provided (which is already guaranteed when `bootstrap_sysadmin` is called). Validating username + password before the fast-path query guarantees consistent fail-fast config hygiene.

## D3. `rhenium-api` Startup Sequence (`backend/apps/rhenium-api/src/main.rs`)

1. `ApiConfig::load_from_env()?`
2. `let storage = StoragePaths::with_config(&config.storage)?;`
3. Prepare storage base directories on a blocking thread before binding HTTP:
   ```rust
   let storage_for_init = storage.clone();
   tokio::task::spawn_blocking(move || storage_for_init.ensure_base_dirs())
       .await
       .map_err(rhenium_core::AppError::internal)??;
   ```
   (Respects the Tokio rule prohibiting blocking `std::fs` inside `async fn`.)
4. `let (pool, cache, mq) = connect_dependencies(&config).await?;`
5. If `let Some(bootstrap) = &config.bootstrap_admin`, call `rhenium_user::bootstrap_sysadmin(&pool, config.auth.password, &bootstrap.username, &bootstrap.password).await?` and log `Created` (with `user_id` and `username`, never password) or `SkippedExistingSysadmin`.
6. Build router, bind `TcpListener`, spawn `judge_result_consumer`, serve with graceful shutdown.

## D4. Live Black-Box HTTP E2E Suite (`backend/apps/rhenium-api/tests/live_e2e.rs`)

- Uses existing workspace dependencies (`reqwest`, `sqlx`, `lapin`, `redis`, `serde_json`, `uuid`, `time`, `zip`, `rhenium-core`, `rhenium-infra`) added only under `[dev-dependencies]` in `backend/apps/rhenium-api/Cargo.toml` — zero changes to `backend/Cargo.lock`.
- Marked `#[ignore = "requires live PostgreSQL, Redis, and RabbitMQ"]` so offline `make check` stays green and fast without containers.
- Reads live infrastructure base settings from env (`E2E_PG_ADMIN_URL` defaulting to `postgres://rhenium:rhenium_dev_pass@127.0.0.1:5432/postgres`, `E2E_REDIS_URL` defaulting to `redis://127.0.0.1:6379/15`, `E2E_AMQP_BASE_URL` defaulting to `amqp://rhenium:rhenium_mq_pass@127.0.0.1:5672`, `E2E_RABBITMQ_MGMT_URL` defaulting to `http://127.0.0.1:15672`, `E2E_RABBITMQ_USER` / `E2E_RABBITMQ_PASS` defaulting to `rhenium` / `rhenium_mq_pass`).
- **Strict 4-way test isolation (zero interference with the running dev stack on `127.0.0.1:8080` / DB `rhenium` / Redis DB 0 / RabbitMQ vhost `/`)**:
  1. **PostgreSQL**: create a disposable database `rhenium_e2e_<uuid_hex>`, apply `db/migrations/0001_init.sql`, `db/migrations/0002_submission_judge_version.sql`, and `db/seed/001_init_rbac_languages.sql` in order, and drop the database (with `WITH (FORCE)`) on teardown.
  2. **Redis**: use Redis DB `15` (`redis://127.0.0.1:6379/15`) and `FLUSHDB` before and after the run.
  3. **RabbitMQ**: create a disposable vhost `rhenium_e2e_<uuid_hex>` via Management HTTP API (`PUT /api/vhosts/{vhost}` + `PUT /api/permissions/{vhost}/{user}` with `configure/write/read = ".*"`), pass `AMQP_URL = <base>/{vhost}` to the spawned `rhenium-api`, and delete the vhost (`DELETE /api/vhosts/{vhost}`) on teardown.
  4. **Storage & Port**: create a temp `DATA_DIR` under `std::env::temp_dir()` and bind `API_BIND_ADDR` to a free ephemeral `127.0.0.1:<port>`.
- Launches the real `CARGO_BIN_EXE_rhenium-api` binary with `RHENIUM_BOOTSTRAP_ADMIN_USERNAME` + `RHENIUM_BOOTSTRAP_ADMIN_PASSWORD`, polls `/health`, runs all 6 E2E journeys, tests bootstrap idempotency across a process restart (verifying no duplicate user and original password still works), and sends `SIGTERM` to verify graceful shutdown.
- **Mandatory E2E journeys covered**:
  1. **Health & OpenAPI**: `GET /health` returns `code = "OK"`, `GET /api-docs/openapi.json` returns 101 operations.
  2. **Bootstrap SysAdmin & Cookie Auth Lifecycle**: login with bootstrap `sysadmin` sets `HttpOnly` `Authorization` cookie (no token in JSON body); `GET /api/users/me` succeeds via Cookie; register student user, login student, update profile, change password, verify RBAC rejection (`403 PERM_FORBIDDEN`) on admin route; logout clears session in Redis.
  3. **User Admin, RBAC, Security, Notice, Issue, Config, Media Upload**: list roles/permissions, admin create user, create/get/update notice, create/comment issue (including anonymous/authenticated `optional_auth`), read/update `system_config`, upload site/avatar PNG image and read it back via `GET /api/uploads/{category}/{filename}` with `image/png` + `nosniff`.
  4. **Problem, Tag, Language, Testcase & Problem Upload**: list seeded languages, create tag, create problem (admin), upload problem image, create/list/preview/download/export(ZIP) testcases, verify public problem list/detail visibility & hidden problem `403`.
  5. **Contest, Access, Lineup, Announcement, Clarification & Rank**: create running contest with lineup & language override, student joins contest, read lineup & contest problem detail, create contest announcement, student submits clarification & staff replies, fetch ACM rank & statistics.
  6. **Submission, `judge.result` MQ Callback & Rejudge**: submit practice & contest solutions, assert `200` + `Pending` + `judge.task` published on RabbitMQ; publish simulated `judge.result` AC message to `rhenium.judge.exchange` (`judge.result`), poll `GET /api/submissions/{id}/status` until `Accepted`, assert `user_statistics`, `problem_statistics`, and contest rank update; trigger `POST /api/admin/rejudge` and verify `judge_version` increments and stale callback is ignored.
- Any real SQL, serialization, middleware, cache, or MQ bug exposed during execution MUST be fixed cleanly in its owning crate with targeted unit regression tests and documented in the audit report.

## D5. Typed Frontend API Client (`frontend/src/api/client.ts`)

- Export `createApiClient(options?)` and default `apiClient` built via `createClient<paths>` from `openapi-fetch`:
  - `baseUrl`: `import.meta.env.VITE_API_ORIGIN ?? ''` (because OpenAPI `paths` already begin with `/api/...`; empty string sends same-origin requests through Vite's `/api` proxy or Nginx).
  - `credentials: 'include'` (required for `HttpOnly` `Authorization` cookies).
- Export `checkHealth(baseUrl?)` helper for `/health` and preserve `ApiEnvelope<T>` + `API_BASE_URL` exports for compatibility.
- Add `frontend/src/api/client.test.ts` verifying request URL construction, `credentials: 'include'`, and response handling via stubbed `fetch`.
- Perform a real live smoke check against the running `rhenium-api` instance (directly and/or through Vite dev proxy).
