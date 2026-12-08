# Design

## Context

See [proposal.md](proposal.md) for motivation and scope. Currently:
- `rhenium-infra::config` loads `ApiConfig` and `JudgerConfig` solely from flat environment variables via `from_lookup`.
- Deployment- and business-tunable parameters (`SessionStore` TTL/renew threshold, `LoginGuardConfig`, password `min_len`/`max_len`, `StoragePaths` `max_image_bytes`, and `rhenium-judger` `go_judge` HTTP request timeout) are hardcoded or unwired.
- Workspace dependency direction is acyclic: `rhenium-core <- rhenium-infra <- rhenium-auth <- rhenium-api`, and `rhenium-core <- rhenium-infra <- rhenium-judger`.
- Eight existing Rust files embed 151–410 lines of inline `#[cfg(test)]` code inside production source files (plus `password.rs` at 147 lines).

## Goals / Non-Goals

**Goals:**
- Provide a clean three-tier configuration boundary: per-service TOML files for deployment/business-tunable parameters, environment variables for secrets and deployment overrides (`env > TOML > safe default`), and PostgreSQL `system_config` reserved for future hot-reloaded admin settings.
- Parse and validate all service configuration at startup with fail-fast guarantees (`#[serde(default, deny_unknown_fields)]` + explicit bounds).
- Structurally prevent credentials (`DATABASE_URL`, `REDIS_URL`, `AMQP_URL`, `GO_JUDGE_TOKEN`) from being placed in TOML config files by omitting them from the TOML schemas.
- Keep `rhenium-api` and `rhenium-judger` configuration schemas strictly isolated (`config/api.example.toml` vs `config/judger.example.toml`).
- Standardize Rust test organization per Option A in `docs/standards/rust.md` and split existing oversized inline test modules with zero behavioral regression.

**Non-Goals:**
- Do not externalize internal engineering constants (`argon2` OWASP cost params, internal Redis TTLs / Moka L1 cache sizing, MQ connect/publish timeouts, error-log channel capacity, shutdown drain timeout, go-judge connect timeout).
- No live/hot TOML reload or heavy layered config framework (`figment` / `config-rs`).
- No changes to database migrations, OpenAPI contracts (`contracts/openapi.json`), or frontend code.

## Decisions

### 1. Per-service TOML files (`Layout 1`) with `toml` + `serde`
- **Choice**: Add `toml` crate and define explicit `#[serde(default, deny_unknown_fields)]` structs for `ApiFileConfig` (`config/api.example.toml`) and `JudgerFileConfig` (`config/judger.example.toml`), loaded when `RHENIUM_CONFIG` is set.
- **Why**: Minimal dependency footprint, comments/arrays in TOML (`cors_allowed_origins = [...]`), strict unknown-field and cross-service rejection, and 100% compatibility with existing `.env` / Compose / `from_lookup` offline tests when `RHENIUM_CONFIG` is unset.

### 2. Structurally exclude secrets from TOML schemas
- **Choice**: `DATABASE_URL`, `REDIS_URL`, `AMQP_URL`, and `GO_JUDGE_TOKEN` come **only** from environment variables (`lookup`), never from TOML keys.
- **Why**: Combined with `deny_unknown_fields`, accidentally placing credentials in a TOML file fails startup immediately.

### 3. Lean config struct ownership in `rhenium-infra::config` (re-exported by `rhenium-auth`)
- **Choice**: Define pure config data structs (`SessionConfig`, `LoginGuardConfig`, `PasswordPolicyConfig`, `AuthConfig`, `StorageConfig`, `GoJudgeConfig`, plus existing `HttpConfig`, `PgConfig`, `MqConfig`) in `rhenium-infra::config` with `Default`, `Serialize`/`Deserialize`, and `validate() -> AppResult<()>`. `rhenium-auth` re-exports `AuthConfig`, `SessionConfig`, `LoginGuardConfig`, and `PasswordPolicyConfig` and wires `SessionStore::with_config`, `LoginGuard::with_config`, and `validate_strong_password_with_policy` (preserving default wrappers so existing callers remain ergonomic).
- **Why**: Preserves the acyclic dependency graph (`rhenium-auth` already depends on `rhenium-infra`), avoids duplicating config structs, and keeps `ApiConfig` as the single startup parser + validator.

### 4. Exact TOML schemas & validation bounds
- **`config/api.example.toml`**:
  - `[server]`: `bind_addr = "0.0.0.0:8080"`, `judger_internal_url = "http://127.0.0.1:8090"`
  - `[http]`: `trust_proxy_headers = true`, `cors_allowed_origins = []`, `request_timeout_secs = 30`, `max_body_bytes = 2097152`
  - `[database]`: `max_connections = 20`, `min_connections = 2`, `acquire_timeout_secs = 5`, `idle_timeout_secs = 600`, `max_lifetime_secs = 1800`
  - `[mq]`: `consumer_prefetch = 8`
  - `[storage]`: `data_dir = "/data/rhenium"`, `max_image_bytes = 10485760`
  - `[auth.session]`: `token_ttl_secs = 3600`, `renew_threshold_secs = 1800`
  - `[auth.login_guard]`: `max_fail_attempts = 5`, `fail_window_secs = 600`, `ip_rate_limit = 10`, `ip_window_secs = 60`
  - `[auth.password]`: `min_len = 8`, `max_len = 64`
- **`config/judger.example.toml`**:
  - `[server]`: `bind_addr = "0.0.0.0:8090"`, `max_concurrency = 8`
  - `[mq]`: `consumer_prefetch = 8`
  - `[storage]`: `data_dir = "/data/rhenium"`
  - `[go_judge]`: `url = "http://127.0.0.1:5050"`, `http_timeout_secs = 180`
- **Validation bounds**:
  - `SessionConfig`: `token_ttl_secs > 0`, `renew_threshold_secs > 0`, `renew_threshold_secs < token_ttl_secs`, both `<= i64::MAX as u64`.
  - `LoginGuardConfig`: all 4 fields `> 0`, windows `<= i64::MAX as u64`.
  - `PasswordPolicyConfig`: `min_len >= 8`, `max_len >= min_len`, `max_len <= 128`.
  - `StorageConfig`: `data_dir` absolute with no `..` or NUL; `max_image_bytes > 0`.
  - `GoJudgeConfig`: `http://` or `https://` URL; `http_timeout_secs > 0`.

### 5. Option A test layout & anti-drift verification
- **Choice**:
  - Document Option A in `docs/standards/rust.md`: black-box behavioral/integration tests in `tests/`; short white-box unit tests (`<= 150` lines) may stay inline; longer white-box tests (`> 150` lines) split into sibling `#[cfg(test)] mod <name>_tests;` files.
  - Split the 9 existing files over/crossing 150 lines (`rhenium-api/src/http.rs`, `rhenium-auth/src/{middleware,rbac,session,password}.rs`, `rhenium-infra/src/{storage,config,db,cache/client}.rs`) into sibling `*_tests.rs` files.
  - Add black-box integration tests in `backend/crates/rhenium-infra/tests/config_loading.rs` parsing the real checked-in `config/api.example.toml` and `config/judger.example.toml` templates to prevent template drift.

## Risks / Trade-offs

- **[New dependency `toml` supply-chain risk]** → Run `cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph all` and `cargo audit --file backend/Cargo.lock`; allow zero advisory exemptions.
- **[Test split losing coverage or widening visibility]** → Use `#[cfg(test)] mod <name>_tests;` child modules so private items stay private and verify total workspace test count grows above the 140-test baseline.

## Migration Plan

1. Backward-compatible rollout: unset `RHENIUM_CONFIG` preserves exact `.env` / Compose behavior.
2. Operators opting into TOML mount/copy `config/api.example.toml` or `config/judger.example.toml`, set `RHENIUM_CONFIG`, and keep credentials in environment variables.
3. Rollback: unset `RHENIUM_CONFIG`.
