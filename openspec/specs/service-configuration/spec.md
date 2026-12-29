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
The API MUST apply `[auth.session].cookie_secure` (`false`, `true`, or `"auto"`, default `false`; overridden by `AUTH_SESSION_COOKIE_SECURE`) to all session cookie issuance, renewal, and clearing, failing startup on invalid values. Deployments using `auto` with `trust_proxy_headers=true` MUST expose `rhenium-api` only behind controlled edge Nginx overwriting `X-Forwarded-Proto`.

#### Scenario: Cookie Secure flag defaults to false and honors TOML and environment overrides
- **WHEN** the API loads without a TOML or environment cookie Secure setting
- **THEN** it uses `false`
- **AND** TOML boolean `true`/`false` or ASCII case-insensitive `"auto"` overrides the default
- **AND** trimmed ASCII case-insensitive `AUTH_SESSION_COOKIE_SECURE` (`true`, `false`, `auto`) overrides TOML

#### Scenario: Fixed Secure modes apply on every transport
- **WHEN** the cookie Secure mode is `true` or `false` and the API writes or clears a session cookie
- **THEN** the cookie includes `Secure` for `true` and omits it for `false`, regardless of transport

#### Scenario: Auto uses the first forwarded protocol when proxy headers are trusted
- **WHEN** the cookie Secure mode is `auto` and proxy headers are trusted behind controlled edge Nginx
- **THEN** the API uses the first non-empty trimmed token from readable UTF-8 `X-Forwarded-Proto` values in header order
- **AND** `https` enables `Secure` and `http` omits it, with ASCII case-insensitive matching
- **AND** absent, non-UTF-8, or unrecognized protocol information falls back to the request URI scheme

#### Scenario: Auto ignores forwarded protocol when proxy headers are not trusted
- **WHEN** the cookie Secure mode is `auto` and proxy headers are not trusted
- **THEN** the API includes `Secure` only when the request URI scheme is HTTPS

#### Scenario: Browser-equivalent RFC 6265bis cookie persistence under Auto mode
- **WHEN** an RFC 6265bis §5.7 compliant client logs in over clean HTTP (with `X-Forwarded-Proto: http`) or trusted HTTPS (with `X-Forwarded-Proto: https`) under `auto` mode
- **THEN** the client stores the issued session cookie and the subsequent request on the same scheme authenticates the same user
- **AND** when the same host already stores a `Secure` cookie from an earlier HTTPS session and the client retries over plain HTTP, the non-`Secure` HTTP `Set-Cookie` is rejected by RFC 6265bis §5.7 step 16 (same-host HTTPS-to-HTTP downgrade is unsupported; recovery requires returning to HTTPS or clearing the site's cookies)

#### Scenario: Unsupported cookie Secure values fail startup
- **WHEN** the TOML setting is an unsupported type or string, or the environment override is empty or has a value other than `true`, `false`, or `auto`
- **THEN** API configuration loading returns an error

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

### Requirement: Login guard configuration supports validated IP rate-limit exemption lists
`ApiConfig` (`[auth.login_guard]` `ip_exempt_list` in `config/api.example.toml` and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` env override) MUST load a validated list of canonical IPv4 or pure colon-hex IPv6 addresses/CIDRs (`prefix >= 1`, zero host bits, no leading zeros, no dotted-quad IPv6, excluding `::ffff:0:0/96`), defaulting to empty with `env > TOML > default` precedence and fail-fast startup validation. `JudgerConfig` MUST reject `[auth]` and ignore `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`.

#### Scenario: Exempt IP list precedence and canonical validation
- **WHEN** `ApiConfig` loads `[auth.login_guard]` with `ip_exempt_list = ["172.16.226.97", "10.10.0.0/16"]` from TOML and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` is unset
- **THEN** `auth.login_guard.ip_exempt_list` contains the validated entries
- **AND** setting `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST="172.16.226.97, 2001:db8::/32"` overrides the TOML list
- **AND** setting `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=""` clears the TOML list to empty

#### Scenario: Invalid exempt IP entries fail fast at startup
- **WHEN** `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` or TOML `ip_exempt_list` contains `"0.0.0.0/0"`, `"::/0"`, `"172.16.226.97/24"`, `"2001:db8::1/32"`, `"::ffff:172.16.226.97"`, `"::ffff:ac10:e261"`, `"2001:db8::192.0.2.1"`, `"172.16.226.97,"`, `"01.2.3.4"`, or `"not-an-ip"`
- **THEN** `ApiConfig` loading returns an error and refuses to start silently

### Requirement: Compose stacks wire loopback production Nginx publishing and exact exemption receive sets
`deploy/compose.prod.yml` MUST publish `nginx` on `"${NGINX_HOST_BIND:-127.0.0.1}:${NGINX_HOST_PORT:-8080}:80"` with a `/health` healthcheck, pass `NGINX_TRUSTED_PROXIES` and `NGINX_REAL_IP_HEADER` to `nginx`, pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` to exact receive set `{nginx, rhenium-api}`, and keep `rabbitmq` without a data volume. `deploy/compose.dev.yml` MUST pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` only to `{rhenium-api}`.

#### Scenario: Production Compose renders approved defaults and minimal required-secret fallback cleanly
- **WHEN** `deploy/compose.prod.yml` is rendered offline with `.env.prod.example`
- **THEN** `nginx` binds `127.0.0.1:8080:80`, declares a `/health` healthcheck, and receives `NGINX_TRUSTED_PROXIES` (excluding `172.16.0.0/16`), `NGINX_REAL_IP_HEADER=X-Forwarded-For`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`
- **AND** `rhenium-api` receives `CORS_ALLOWED_ORIGINS=https://acm.ujn.edu.cn`, `AUTH_SESSION_COOKIE_SECURE=auto`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`
- **AND** `rhenium-judger` and all other services receive no `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, `AUTH_SESSION_COOKIE_SECURE`, `DATABASE_URL`, or `REDIS_URL`, and `rabbitmq` mounts no `/var/lib/rabbitmq` volume
- **AND** when rendered with synthetic placeholders for only the four `:?` required secrets and all new variables unset, `nginx` defaults to `127.0.0.1:8080:80` and `X-Forwarded-For`, `rhenium-api` defaults `AUTH_SESSION_COOKIE_SECURE=auto`, and `{nginx, rhenium-api}` receive explicit empty-string `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=""`

#### Scenario: Development Compose passes AUTH_LOGIN_GUARD_IP_EXEMPT_LIST only to rhenium-api
- **WHEN** `deploy/compose.dev.yml` is rendered offline with `.env.dev.example` or `.env.example`
- **THEN** `rhenium-api` is the sole service receiving `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, while `rhenium-judger`, `nginx`, and all other dev services omit it

### Requirement: Production Nginx restores trusted-proxy client IPs and exempts configured IPs from rate limits
`deploy/nginx/15-rhenium-proxy.sh` MUST validate `NGINX_TRUSTED_PROXIES`, `NGINX_REAL_IP_HEADER`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` with the same canonical grammar as Rust fail-fast before atomically writing `/etc/nginx/conf.d/rhenium-proxy.inc`. `deploy/nginx/prod.conf` MUST restore client IPs via `real_ip_recursive on`, exempt matching post-`realip` IPs from `auth_limit` and `api_limit`, honor `X-Forwarded-Proto` only from trusted TCP peers, and set 180s API proxy timeouts.

#### Scenario: Nginx proxy entrypoint rejects injection or malformed entries and renders valid directives
- **WHEN** `deploy/nginx/15-rhenium-proxy.sh` executes with valid `NGINX_TRUSTED_PROXIES`, `NGINX_REAL_IP_HEADER`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`
- **THEN** it atomically writes valid `set_real_ip_from`, `real_ip_header`, `real_ip_recursive on`, `geo $realip_remote_addr $rhenium_from_trusted_proxy`, and `geo $rhenium_rate_limit_exempt` directives
- **AND** when given any invalid entry from the shared canonical vector (including dotted-quad IPv6, `/0`, non-canonical CIDR, disallowed header, or directive injection), it exits non-zero without overwriting the target file

#### Scenario: Isolated Nginx runtime enforces restoration, spoofing rejection, dual rate limits, and protocol trust
- **WHEN** `nginx:1.27-alpine` runs the generated `rhenium-proxy.inc` and `deploy/nginx/prod.conf` against an isolated synthetic echo upstream
- **THEN** a normal client behind a trusted proxy receives its restored `X-Real-IP` and trips both `auth_limit` and `api_limit` on burst, whereas WebVPN `172.16.226.97` receives `X-Real-IP: 172.16.226.97` and passes both bursts
- **AND** an untrusted direct peer spoofing `X-Forwarded-For: 172.16.226.97` and `X-Forwarded-Proto: https` keeps its peer IP, receives `X-Forwarded-Proto: http`, and remains rate-limited
- **AND** a trusted proxy forwarding `172.16.226.97, 8.8.8.8` resolves to non-exempt `8.8.8.8`, and `10.2.3.4, 172.16.226.97` stops at `172.16.226.97` without trusting `10.2.3.4`
- **AND** both `X-Forwarded-For` and `X-Real-IP` real-IP header modes and empty lists behave as specified; if the container runtime image is unavailable offline, this runtime check MUST be reported as UNVERIFIED and treated as a pre-deployment blocker

### Requirement: Production Compose defaults the API cookie Secure mode to auto
`deploy/compose.prod.yml` MUST set `AUTH_SESSION_COOKIE_SECURE` for `rhenium-api` only and default it to `auto` when unset, while honoring explicit `true` and `false` overrides. `.env.prod.example` MUST document the `auto` default, note that existing `.env.prod.local` overrides pinned to `true` are not changed automatically, and note rollback scope.

#### Scenario: Render production Compose across example, unset, true, and false overrides
- **WHEN** `deploy/compose.prod.yml` renders with `.env.prod.example`, with `AUTH_SESSION_COOKIE_SECURE` unset, with `AUTH_SESSION_COOKIE_SECURE=true`, and with `AUTH_SESSION_COOKIE_SECURE=false`
- **THEN** only `rhenium-api` receives `AUTH_SESSION_COOKIE_SECURE`
- **AND** the rendered values are `auto`, `auto`, `true`, and `false` respectively
