## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Container images and Compose stacks enforce defense-in-depth go-judge configuration
The stack MUST provide a digest-pinned `deploy/docker/Dockerfile.go-judge` (7 toolchains, SHA-256-verified `/usr/include/testlib.h`, `/version` healthcheck) and configure `go-judge` with `ES_AUTH_TOKEN`, `ES_NO_FALLBACK=true`, `ES_FILE_TIMEOUT`, zero testcase mounts, loopback dev binding, and internal-only prod networking. `Dockerfile.judger` MUST copy `config/languages.toml` and initialize `/data/rhenium/judge/testcase`.

#### Scenario: Production Compose wires tokens and isolates go-judge on internal_judge_net
- **WHEN** the production Compose definition is inspected or deployed
- **THEN** `go-judge` builds from `deploy/docker/Dockerfile.go-judge`, requires `GO_JUDGE_TOKEN` via `ES_AUTH_TOKEN`, sets `ES_NO_FALLBACK=true`, publishes no host ports, mounts no testcase volumes, and joins only `internal_judge_net`
- **AND** `rhenium-judger` receives `GO_JUDGE_TOKEN` and `JUDGER_INTERNAL_TOKEN` while still receiving no `DATABASE_URL` or `REDIS_URL`
