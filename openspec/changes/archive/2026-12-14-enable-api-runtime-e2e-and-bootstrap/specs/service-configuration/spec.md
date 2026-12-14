## ADDED Requirements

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
