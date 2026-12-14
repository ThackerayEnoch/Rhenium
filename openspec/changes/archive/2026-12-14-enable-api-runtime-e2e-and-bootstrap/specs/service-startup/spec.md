## ADDED Requirements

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
