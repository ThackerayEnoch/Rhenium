# Service Configuration Delta Specification

## MODIFIED Requirements

### Requirement: Service configuration files exclude secrets and isolate process boundaries
Tracked service configuration templates (`config/api.example.toml` and `config/judger.example.toml`) MUST NOT contain plaintext database, Redis, RabbitMQ, or sandbox credentials, and the judger configuration schema MUST reject API-only sections such as PostgreSQL, Redis, HTTP, or auth settings.

#### Scenario: Judger rejects API-only sections or secret keys in its TOML file
- **WHEN** a TOML file containing `[database]`, `[http]`, `[auth]`, or secret keys (`amqp_url`, `go_judge_token`) is passed to judger configuration loading
- **THEN** judger configuration loading fails fast with a parse or validation error

#### Scenario: API configuration exposes deployment and business-tunable sections
- **WHEN** API configuration is loaded from TOML and environment variables
- **THEN** it provides validated settings for server, HTTP governance, PostgreSQL pool, RabbitMQ prefetch, storage (`data_dir`, `max_image_bytes`, `max_testcase_archive_bytes`, `max_testcase_uncompressed_bytes`), and auth (`session`, `login_guard`, `password` length policy)
- **AND** it does not require judger-only settings

#### Scenario: Judger configuration exposes judger deployment sections only
- **WHEN** judger configuration is loaded from TOML and environment variables
- **THEN** it provides validated settings for bind address, max concurrency, RabbitMQ prefetch, storage (`data_dir`), and go-judge URL and HTTP request timeout
- **AND** it does not read or require `DATABASE_URL` or `REDIS_URL`

## ADDED Requirements

### Requirement: Storage configuration externalizes testcase archive and uncompressed size limits
`StorageConfig` in `ApiConfig` MUST support `max_testcase_archive_bytes` (default 100 MiB, env `STORAGE_MAX_TESTCASE_ARCHIVE_BYTES`) and `max_testcase_uncompressed_bytes` (default 256 MiB, env `STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES`) under `[storage]` in `config/api.example.toml`, rejecting zero values or `max_testcase_uncompressed_bytes < max_testcase_archive_bytes`.

#### Scenario: Testcase storage limits honor TOML, environment precedence, and validation bounds
- **WHEN** `ApiConfig` loads `[storage]` limits from TOML and environment overrides
- **THEN** `STORAGE_MAX_TESTCASE_ARCHIVE_BYTES` and `STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES` override TOML values and fail fast when zero or when uncompressed limit is smaller than archive limit
