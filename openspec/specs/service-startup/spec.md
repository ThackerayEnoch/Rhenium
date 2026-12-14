# service-startup Specification

## Purpose

Defines when Rhenium services may begin accepting HTTP traffic based on the availability of their required infrastructure dependencies, without expanding the public HTTP health contract.

## Requirements

### Requirement: API startup fails when a required dependency is unavailable
The API process MUST successfully connect to PostgreSQL, Redis, and RabbitMQ before it begins listening for HTTP requests.

#### Scenario: A required API dependency cannot be reached
- **WHEN** PostgreSQL, Redis, or RabbitMQ cannot be connected to during API startup
- **THEN** startup returns an error and the process exits unsuccessfully
- **AND** the API does not begin listening for HTTP requests

#### Scenario: All required API dependencies are reachable
- **WHEN** the API connects successfully to PostgreSQL, Redis, and RabbitMQ during startup
- **THEN** it may begin listening for HTTP requests

### Requirement: Judger startup fails when RabbitMQ is unavailable
The judger process MUST successfully connect to RabbitMQ before it begins listening for HTTP requests.

#### Scenario: RabbitMQ cannot be reached by the judger
- **WHEN** the judger cannot connect to RabbitMQ during startup
- **THEN** startup returns an error and the process exits unsuccessfully
- **AND** the judger does not begin listening for HTTP requests

#### Scenario: RabbitMQ is reachable by the judger
- **WHEN** the judger connects successfully to RabbitMQ during startup
- **THEN** it may begin listening for HTTP requests

### Requirement: Infrastructure startup does not change the public health contract
Dependency connection checks MUST complete before service binding, and MUST NOT change the existing public `/health` response or introduce a readiness endpoint in this change.

#### Scenario: Anonymous health request after successful startup
- **WHEN** an unauthenticated client requests the existing `/health` endpoint after the service has started
- **THEN** the endpoint retains its existing public response behavior
- **AND** no new readiness HTTP endpoint is required by this capability

### Requirement: API startup prepares configured storage base directories before listening
During startup, `rhenium-api` MUST ensure its configured storage base directories exist using `StoragePaths::ensure_base_dirs()` on a blocking worker thread before binding its HTTP listener. If the configured `DATA_DIR` cannot be created or accessed, startup MUST fail fast.

#### Scenario: Unwritable storage directory stops API startup before binding
- **WHEN** `rhenium-api` starts with a configured `DATA_DIR` whose base directories cannot be created
- **THEN** startup returns an error before binding the HTTP listener

#### Scenario: Writable storage directory initializes all base subdirectories
- **WHEN** `rhenium-api` starts with a writable `DATA_DIR`
- **THEN** upload, testcase, and temporary base subdirectories are created before the HTTP listener begins accepting traffic

### Requirement: API startup idempotently bootstraps an initial sysadmin when configured
When `bootstrap_admin` credentials are configured in `ApiConfig`, `rhenium-api` MUST invoke idempotent initial `sysadmin` bootstrap after connecting to PostgreSQL and before binding its HTTP listener.

#### Scenario: Fresh database with no active sysadmin creates the initial sysadmin
- **WHEN** `rhenium-api` starts with valid `RHENIUM_BOOTSTRAP_ADMIN_USERNAME` and `RHENIUM_BOOTSTRAP_ADMIN_PASSWORD` and the database contains no active `sysadmin` account
- **THEN** a new enabled `user_account` with `password_initialized = true`, matching `user_statistics`, and `sysadmin` `user_role` assignment is created atomically under the `sysadmin` role serialization lock
- **AND** the account can authenticate immediately via `POST /api/auth/login`

#### Scenario: Existing active sysadmin causes idempotent skip without mutation
- **WHEN** `rhenium-api` starts with bootstrap credentials while at least one active `sysadmin` account already exists
- **THEN** bootstrap succeeds as a no-op without creating a duplicate account or altering any existing user's password or roles

#### Scenario: Conflicting existing non-sysadmin username fails fast instead of silent privilege escalation
- **WHEN** no active `sysadmin` exists but the requested bootstrap username already belongs to an existing account in `user_account`
- **THEN** startup fails fast with a conflict error and does not grant `sysadmin` to the existing account
