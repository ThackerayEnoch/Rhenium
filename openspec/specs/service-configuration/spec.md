# service-configuration Specification

## Purpose

Defines the runtime configuration boundary between the API service and stateless judger so each process receives only the settings needed for its responsibilities.

## Requirements

### Requirement: API configuration contains API-owned dependencies
The API process MUST obtain its bind address and PostgreSQL, Redis, and RabbitMQ connection settings from API configuration.

#### Scenario: Start API with its required configuration
- **WHEN** the API configuration is loaded
- **THEN** it provides the API bind address and PostgreSQL, Redis, and RabbitMQ connection settings
- **AND** it does not require judger-only settings to be present

### Requirement: Judger configuration excludes business database and cache access
The judger process MUST be configurable without PostgreSQL or business Redis connection settings.

#### Scenario: Load judger configuration
- **WHEN** the judger loads its runtime configuration
- **THEN** it obtains its bind address, RabbitMQ connection settings, and go-judge connection settings
- **AND** it does not read or require `DATABASE_URL` or `REDIS_URL`

#### Scenario: Run judger from the development or production Compose service
- **WHEN** the judger service is configured by the supported development or production Compose file
- **THEN** the service receives no `DATABASE_URL` or `REDIS_URL` environment variable

### Requirement: Services load optional per-service TOML configuration with environment override precedence
Each service MUST support an optional TOML configuration file path via `RHENIUM_CONFIG` while applying strict precedence `environment variable > TOML file > safe code default`. When `RHENIUM_CONFIG` is unset, the service MUST load from environment variables and defaults without error.

#### Scenario: Environment variable overrides a TOML file value
- **WHEN** `RHENIUM_CONFIG` points to a valid service TOML file setting a tunable parameter and the corresponding environment variable sets a different valid value
- **THEN** the loaded configuration uses the environment variable value
- **AND** all unspecified fields fall back to the TOML value or safe default

#### Scenario: Startup without a TOML configuration file
- **WHEN** `RHENIUM_CONFIG` is not set and valid environment variables (or none) are provided
- **THEN** the service loads successfully using environment overrides and safe defaults

#### Scenario: Startup fails fast on missing file, syntax error, unknown key, or invalid value
- **WHEN** `RHENIUM_CONFIG` points to a missing file, malformed TOML, an unknown configuration field, or a value violating validation bounds
- **THEN** configuration loading returns an error and refuses to start silently

### Requirement: Service configuration files exclude secrets and isolate process boundaries
Tracked TOML templates MUST exclude credentials, and `JudgerConfig` MUST reject API-only sections or secret TOML keys. `ApiConfig` MUST load optional redacted `JUDGER_INTERNAL_TOKEN` from environment only (rejected in TOML); `JudgerConfig` MUST support `node_id`, env-only redacted `JUDGER_INTERNAL_TOKEN`, redacted `go_judge.token`, and optional `RHENIUM_LANGUAGES_CONFIG`.

#### Scenario: Judger rejects API-only sections or secret keys in its TOML file
- **WHEN** a TOML file containing `[database]`, `[http]`, `[auth]`, or secret keys (`amqp_url`, `go_judge_token`, `internal_token`) is passed to judger configuration loading
- **THEN** judger configuration loading fails fast with a parse or validation error
- **AND** formatting `JudgerConfig` or `GoJudgeConfig` with `Debug` never prints plaintext tokens

#### Scenario: API configuration exposes deployment and business-tunable sections
- **WHEN** API configuration is loaded from TOML and environment variables
- **THEN** it provides validated settings for server, HTTP governance, PostgreSQL pool, RabbitMQ prefetch, storage (`data_dir`, `max_image_bytes`, `max_testcase_archive_bytes`, `max_testcase_uncompressed_bytes`), and auth (`session`, `login_guard`, `password` length policy)
- **AND** it does not require judger-only settings

#### Scenario: API configuration loads optional env-only judger internal token and redacts Debug output
- **WHEN** `ApiConfig` loads with `JUDGER_INTERNAL_TOKEN` set in the environment
- **THEN** `judger_internal_token` is populated (trimmed non-empty) and redacted in `Debug` output
- **AND** any TOML file declaring `judger_internal_token` fails fast as an unknown field

#### Scenario: Judger configuration exposes judger deployment sections only
- **WHEN** judger configuration is loaded from TOML and environment variables
- **THEN** it provides validated settings for bind address, `node_id`, max concurrency, RabbitMQ prefetch, storage (`data_dir`), go-judge URL and HTTP request timeout, optional env-only `internal_token`, and optional `languages_config` path
- **AND** it does not read or require `DATABASE_URL` or `REDIS_URL`

### Requirement: Session configuration exposes an explicit cookie Secure flag for HTTP dev and HTTPS prod
`ApiConfig` (`[auth.session]` in `config/api.example.toml` and `AUTH_SESSION_COOKIE_SECURE` environment override) MUST expose `cookie_secure: bool` defaulting to `false` so local HTTP development works while production HTTPS deployments enforce the `Secure` cookie attribute.

#### Scenario: Cookie Secure flag defaults to false and honors TOML and environment overrides
- **WHEN** `ApiConfig` loads with default settings
- **THEN** `auth.session.cookie_secure` is `false`
- **AND** setting `cookie_secure = true` in TOML or `AUTH_SESSION_COOKIE_SECURE=true` in the environment enables `Secure` on login/logout `Set-Cookie` headers

### Requirement: Storage configuration externalizes testcase archive and uncompressed size limits
`StorageConfig` in `ApiConfig` MUST support `max_testcase_archive_bytes` (default 100 MiB, env `STORAGE_MAX_TESTCASE_ARCHIVE_BYTES`) and `max_testcase_uncompressed_bytes` (default 256 MiB, env `STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES`) under `[storage]` in `config/api.example.toml`, rejecting zero values or `max_testcase_uncompressed_bytes < max_testcase_archive_bytes`.

#### Scenario: Testcase storage limits honor TOML, environment precedence, and validation bounds
- **WHEN** `ApiConfig` loads `[storage]` limits from TOML and environment overrides
- **THEN** `STORAGE_MAX_TESTCASE_ARCHIVE_BYTES` and `STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES` override TOML values and fail fast when zero or when uncompressed limit is smaller than archive limit

### Requirement: API configuration externalizes submission cooldown and per-minute rate-limit bounds
`ApiConfig` MUST expose `SubmissionConfig` (`cooldown_secs` defaulting to `3`, env `SUBMISSION_COOLDOWN_SECS`; `max_per_minute` defaulting to `20`, env `SUBMISSION_MAX_PER_MINUTE`) under `[submission]` in `config/api.example.toml`, rejecting `max_per_minute == 0`, `max_per_minute > 10000`, or `cooldown_secs > 3600`, while `JudgerConfig` MUST reject the `[submission]` section.

#### Scenario: Submission rate-limit settings honor TOML and environment precedence while judger rejects API submission config
- **WHEN** `ApiConfig` loads `[submission]` from TOML with `SUBMISSION_COOLDOWN_SECS` and `SUBMISSION_MAX_PER_MINUTE` overrides
- **THEN** environment variables take precedence over TOML and defaults, invalid bounds fail fast, and `JudgerConfig` refuses any TOML containing `[submission]`

### Requirement: API configuration supports optional environment-only bootstrap administrator credentials
`ApiConfig` MUST support an optional `bootstrap_admin` setting loaded exclusively from `RHENIUM_BOOTSTRAP_ADMIN_USERNAME` and `RHENIUM_BOOTSTRAP_ADMIN_PASSWORD` environment variables. Tracked TOML configuration templates and TOML file loaders MUST NOT accept bootstrap administrator credentials, and `Debug` formatting MUST redact the password.

#### Scenario: Both bootstrap environment variables are unset
- **WHEN** neither `RHENIUM_BOOTSTRAP_ADMIN_USERNAME` nor `RHENIUM_BOOTSTRAP_ADMIN_PASSWORD` is set
- **THEN** `ApiConfig` loads with `bootstrap_admin` equal to `None`
- **AND** API startup proceeds without creating a bootstrap administrator

#### Scenario: Partial or empty bootstrap credentials fail fast
- **WHEN** only one of `RHENIUM_BOOTSTRAP_ADMIN_USERNAME` or `RHENIUM_BOOTSTRAP_ADMIN_PASSWORD` is set, or either value is blank
- **THEN** `ApiConfig` loading returns an error and refuses to start

#### Scenario: TOML rejects bootstrap administrator fields and Debug redacts password
- **WHEN** a TOML file attempts to declare bootstrap administrator keys
- **THEN** TOML parsing fails fast due to unknown fields
- **AND** formatting `ApiConfig` or `BootstrapAdminConfig` with `Debug` never prints the plaintext password

### Requirement: Container images and Compose stacks enforce defense-in-depth go-judge configuration
The stack MUST provide a digest-pinned `deploy/docker/Dockerfile.go-judge` (7 toolchains, SHA-256-verified `/usr/include/testlib.h`, `/version` healthcheck) and configure `go-judge` with `ES_AUTH_TOKEN`, `ES_NO_FALLBACK=true`, `ES_FILE_TIMEOUT`, zero testcase mounts, loopback dev binding, and internal-only prod networking. `Dockerfile.judger` MUST copy `config/languages.toml` and initialize `/data/rhenium/judge/testcase`.

#### Scenario: Production Compose wires tokens and isolates go-judge on internal_judge_net
- **WHEN** the production Compose definition is inspected or deployed
- **THEN** `go-judge` builds from `deploy/docker/Dockerfile.go-judge`, requires `GO_JUDGE_TOKEN` via `ES_AUTH_TOKEN`, sets `ES_NO_FALLBACK=true`, publishes no host ports, mounts no testcase volumes, and joins only `internal_judge_net`
- **AND** `rhenium-judger` receives `GO_JUDGE_TOKEN` and `JUDGER_INTERNAL_TOKEN` while still receiving no `DATABASE_URL` or `REDIS_URL`

### Requirement: API configuration externalizes distributed cache lock and authz TTL settings
`ApiConfig` MUST expose a validated `[cache]` section (`v2_read_enabled`, `lock_lease_ms` in `2000..=60000`, `lock_renew_interval_ms` with `>= 250` and `renew * 2 < lease`, `lock_wait_budget_ms`, `loader_deadline_ms`, `negative_ttl_secs`, `authz_max_ttl_secs` in `1..=900`) in `config/api.example.toml` with `CACHE_*` environment overrides, failing fast on invalid bounds, while `JudgerConfig` MUST reject `[cache]`.

#### Scenario: API validates coupled [cache] settings and judger rejects [cache]
- **WHEN** `ApiConfig` loads `[cache]` with `CACHE_LOCK_LEASE_MS=5000`, `CACHE_LOCK_RENEW_INTERVAL_MS=1500`, and `CACHE_AUTHZ_MAX_TTL_SECS=900`
- **THEN** environment overrides take precedence over TOML and defaults, invalid bounds (such as `lock_renew_interval_ms * 2 >= lock_lease_ms` or `authz_max_ttl_secs > 900`) fail fast at startup, and `JudgerConfig` rejects TOML files containing `[cache]`

### Requirement: Optional legacy HUSTOJ login settings are environment-only, isolated, and redacted
The API process MUST load optional `HUSTOJ_SESSION_DIR`, `HUSTOJ_SESSION_MAX_AGE_SECS` (default `1440`, validated `1..=86400`), and `HUSTOJ_LEGACY_MYSQL_URL` strictly from environment variables (rejected in TOML and excluded from `JudgerConfig`) for removable `legacy_hustoj`. `HUSTOJ_LEGACY_MYSQL_URL` MUST be redacted in `Debug`, syntax-validated fail-fast when set, and connected lazily; Compose defaults MUST NOT add host mounts.

#### Scenario: Legacy HUSTOJ environment variables unset or configured safely
- **WHEN** `HUSTOJ_SESSION_DIR` and `HUSTOJ_LEGACY_MYSQL_URL` are unset
- **THEN** `rhenium-api` starts normally with legacy disk reading and MySQL migration disabled, and default `deploy/compose.dev.yml` and `deploy/compose.prod.yml` render cleanly without legacy volume mounts
- **AND** when `HUSTOJ_LEGACY_MYSQL_URL` is set to a valid MySQL URL, `Debug` output redacts the credential string and startup does not block on remote MySQL reachability
- **AND** malformed `HUSTOJ_LEGACY_MYSQL_URL`, out-of-range `HUSTOJ_SESSION_MAX_AGE_SECS`, or TOML files declaring legacy HUSTOJ fields fail fast at startup
- **AND** composing with `deploy/compose.legacy-hustoj.example.yml` passes configured opt-in mount and env values without echoing secrets

### Requirement: Compose stacks pass optional ADMIN_BATCH_FIXED_INITIAL_PASSWORD only to rhenium-api without committing secrets
`deploy/compose.dev.yml` and `deploy/compose.prod.yml` MUST pass optional `ADMIN_BATCH_FIXED_INITIAL_PASSWORD: ${ADMIN_BATCH_FIXED_INITIAL_PASSWORD:-}` exclusively to `rhenium-api` (never to `rhenium-judger` or frontend bundles), and `.env.example` / `.env.prod.example` MUST document commented placeholders without committing any real password value.

#### Scenario: Compose rendering passes ADMIN_BATCH_FIXED_INITIAL_PASSWORD to rhenium-api only
- **WHEN** `deploy/compose.dev.yml` and `deploy/compose.prod.yml` are rendered offline with `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` unset or set to a test value
- **THEN** `rhenium-api` receives empty string when unset (keeping fixed-initial-password mode safely unavailable) and receives the configured value when set
- **AND** `rhenium-judger` never receives `ADMIN_BATCH_FIXED_INITIAL_PASSWORD`, and tracked `.env.example` / `.env.prod.example` contain no real secret
