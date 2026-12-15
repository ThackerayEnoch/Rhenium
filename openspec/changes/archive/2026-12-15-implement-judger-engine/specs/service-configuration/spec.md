# service-configuration Delta Specification

## MODIFIED Requirements

### Requirement: Service configuration files exclude secrets and isolate process boundaries
Tracked TOML templates (`config/api.example.toml`, `config/judger.example.toml`) MUST NOT contain credentials, and `JudgerConfig` MUST reject API-only sections or secret TOML keys. `JudgerConfig` MUST support `node_id` (`JUDGER_NODE_ID`, default `"rhenium-judger"`), env-only redacted `JUDGER_INTERNAL_TOKEN`, redacted `go_judge.token`, and optional `RHENIUM_LANGUAGES_CONFIG`.

#### Scenario: Judger rejects API-only sections or secret keys in its TOML file
- **WHEN** a TOML file containing `[database]`, `[http]`, `[auth]`, or secret keys (`amqp_url`, `go_judge_token`, `internal_token`) is passed to judger configuration loading
- **THEN** judger configuration loading fails fast with a parse or validation error
- **AND** formatting `JudgerConfig` or `GoJudgeConfig` with `Debug` never prints plaintext tokens

#### Scenario: API configuration exposes deployment and business-tunable sections
- **WHEN** API configuration is loaded from TOML and environment variables
- **THEN** it provides validated settings for server, HTTP governance, PostgreSQL pool, RabbitMQ prefetch, storage (`data_dir`, `max_image_bytes`, `max_testcase_archive_bytes`, `max_testcase_uncompressed_bytes`), and auth (`session`, `login_guard`, `password` length policy)
- **AND** it does not require judger-only settings

#### Scenario: Judger configuration exposes judger deployment sections only
- **WHEN** judger configuration is loaded from TOML and environment variables
- **THEN** it provides validated settings for bind address, `node_id`, max concurrency, RabbitMQ prefetch, storage (`data_dir`), go-judge URL and HTTP request timeout, optional env-only `internal_token`, and optional `languages_config` path
- **AND** it does not read or require `DATABASE_URL` or `REDIS_URL`
