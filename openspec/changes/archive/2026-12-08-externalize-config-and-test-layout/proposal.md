# Proposal

## Why

Rhenium currently loads only a subset of infrastructure settings through flat environment variables while hardcoding several deployment- and business-tunable parameters (session expiry/renewal, login lockout/rate limits, password length policy, image upload size limit, and judger HTTP request timeout). At the same time, eight existing Rust source files embed 151–410 lines of inline `#[cfg(test)]` code inside production modules (plus `password.rs` at 147 lines), reducing readability and increasing diff/context noise before Step 3 business domain development begins.

Externalizing only the parameters that genuinely change across deployments or business operations into per-service TOML files (with environment variable overrides) and standardizing test placement now keeps configuration lean and code clean without over-exposing internal engineering constants.

## What Changes

- **Per-service TOML configuration with environment overrides (Layout 1)**:
  - Add tracked configuration templates `config/api.example.toml` and `config/judger.example.toml` with documented defaults and zero plaintext secrets.
  - Add optional TOML loading via `RHENIUM_CONFIG` with strict precedence `environment variable > TOML file > safe code default`. When `RHENIUM_CONFIG` is unset, both services remain 100% compatible with existing `.env` / Compose environments.
  - Enforce strict deserialization (`#[serde(default, deny_unknown_fields)]`), structurally exclude secrets (`DATABASE_URL`, `REDIS_URL`, `AMQP_URL`, `GO_JUDGE_TOKEN`) from TOML schemas, and fail fast on invalid values.
- **Externalize deployment- and business-tunable parameters only**:
  - **API (`config/api.example.toml`)**:
    - `[server]`: `bind_addr`, `judger_internal_url`
    - `[http]`: `trust_proxy_headers`, `cors_allowed_origins`, `request_timeout_secs`, `max_body_bytes`
    - `[database]`: `max_connections`, `min_connections`, `acquire_timeout_secs`, `idle_timeout_secs`, `max_lifetime_secs`
    - `[mq]`: `consumer_prefetch`
    - `[storage]`: `data_dir`, `max_image_bytes`
    - `[auth.session]`: `token_ttl_secs`, `renew_threshold_secs`
    - `[auth.login_guard]`: `max_fail_attempts`, `fail_window_secs`, `ip_rate_limit`, `ip_window_secs`
    - `[auth.password]`: `min_len`, `max_len`
  - **Judger (`config/judger.example.toml`)**:
    - `[server]`: `bind_addr`, `max_concurrency`
    - `[mq]`: `consumer_prefetch`
    - `[storage]`: `data_dir`
    - `[go_judge]`: `url`, `http_timeout_secs`
- **Test layout standardization (Option A) and existing-code remediation**:
  - Document Option A test placement and three-tier configuration boundaries in `docs/standards/rust.md`.
  - Split existing production files whose inline `#[cfg(test)]` blocks exceed 150 lines (and `password.rs` crossing 150 lines with new policy tests) into sibling `*_tests.rs` submodule files with zero behavioral regression.

### Out of Scope

- Exposing internal engineering constants that rarely change in deployment or business operations (Argon2id OWASP cost parameters, internal Redis key TTLs and L1 Moka sizing, MQ connect/publish timeouts, error-log channel capacity, shutdown drain timeout, go-judge connect timeout).
- Dynamic admin-editable runtime settings in PostgreSQL `system_config` (hot-reloaded in Step 3+).
- Hot-reloading TOML files without process restart.
- Storing credentials in tracked TOML files.
- Changes to database migrations, OpenAPI contracts (`contracts/openapi.json`), frontend code, or `go-judge` sandbox isolation.

## Capabilities

### New Capabilities

(None — this change refines existing runtime configuration, authentication session, and password policy capabilities.)

### Modified Capabilities

- `service-configuration`: Extend API and Judger configuration loading to support per-service TOML files (`RHENIUM_CONFIG`), `env > TOML > default` precedence, unknown-field and secret-key rejection, and deployment/business-tunable sections while preserving strict API/Judger isolation.
- `auth-session`: Make `SessionStore` TTL / renewal threshold and `LoginGuard` limits configurable from validated startup configuration rather than hardcoded constants.
- `password-hashing`: Make password minimum and maximum length bounds configurable via validated `PasswordPolicyConfig` with mandatory security lower/upper bounds (`8 <= min_len <= max_len <= 128`).

## Impact

- **Dependencies**: Add `toml` crate to `backend/Cargo.toml` (workspace) and `backend/crates/rhenium-infra/Cargo.toml`; must pass `cargo deny check all` and `cargo audit` with zero advisory exemptions.
- **Crates & Binaries**: `rhenium-infra` (`config`, `storage`, `db`, `cache/client`), `rhenium-auth` (`session`, `login_guard`, `password`, `rbac`, `middleware`), `rhenium-api` (`main`, `http`), `rhenium-judger` (`main`).
- **Config & Docs**: New `config/api.example.toml`, `config/judger.example.toml`; updated `.env.example` and `docs/standards/rust.md`.
- **Contracts & DB**: Zero OpenAPI schema changes, zero `ts-rs` changes, zero SQL migration changes.
