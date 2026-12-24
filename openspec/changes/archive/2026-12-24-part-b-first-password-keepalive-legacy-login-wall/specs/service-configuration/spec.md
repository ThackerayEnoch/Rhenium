## ADDED Requirements

### Requirement: Optional legacy HUSTOJ login settings are environment-only, isolated, and redacted
The API process MUST load optional `HUSTOJ_SESSION_DIR`, `HUSTOJ_SESSION_MAX_AGE_SECS` (default `1440`, validated `1..=86400`), and `HUSTOJ_LEGACY_MYSQL_URL` strictly from environment variables (rejected in TOML and excluded from `JudgerConfig`) for removable `legacy_hustoj`. `HUSTOJ_LEGACY_MYSQL_URL` MUST be redacted in `Debug`, syntax-validated fail-fast when set, and connected lazily; Compose defaults MUST NOT add host mounts.

#### Scenario: Legacy HUSTOJ environment variables unset or configured safely
- **WHEN** `HUSTOJ_SESSION_DIR` and `HUSTOJ_LEGACY_MYSQL_URL` are unset
- **THEN** `rhenium-api` starts normally with legacy disk reading and MySQL migration disabled, and default `deploy/compose.dev.yml` and `deploy/compose.prod.yml` render cleanly without legacy volume mounts
- **AND** when `HUSTOJ_LEGACY_MYSQL_URL` is set to a valid MySQL URL, `Debug` output redacts the credential string and startup does not block on remote MySQL reachability
- **AND** malformed `HUSTOJ_LEGACY_MYSQL_URL`, out-of-range `HUSTOJ_SESSION_MAX_AGE_SECS`, or TOML files declaring legacy HUSTOJ fields fail fast at startup
- **AND** composing with `deploy/compose.legacy-hustoj.example.yml` passes configured opt-in mount and env values without echoing secrets
