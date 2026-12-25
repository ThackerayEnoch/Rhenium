## MODIFIED Requirements

### Requirement: Administrative system configuration updates require permission, validate known schemas, audit, and invalidate cache
`GET /api/admin/system-configs` MUST require `system_config:view` and return rows with revisions. `PUT /api/admin/system-configs/{key}` MUST require `system_config:update`, update only existing keys, validate `site.basic` (`footer` <= 512 chars), `home.banners`, `auth.policy` (including `allow_legacy_login`), and `site.features`, increment revision, audit `operation_log`, bump `config_public`, and invalidate cache after commit.

#### Scenario: Updating auth.policy with malformed JSON schema is rejected
- **WHEN** an administrator with `system_config:update` and the current revision sends a configuration value of `{"allow_register": "yes"}` or `{"allow_register": true, "require_student_no": false, "allow_legacy_login": "yes"}` to `PUT /api/admin/system-configs/auth.policy`
- **THEN** the API rejects the update with HTTP 400 (`ErrorCode::ValidationFailed`) and leaves `system_config` and `cache_epoch` unchanged
- **AND** the same validation status and error code apply to invalid schemas for other registered keys (including `site.basic.footer` exceeding 512 characters or containing NUL)

#### Scenario: Updating auth.policy with allow_legacy_login commits and refreshes policy
- **WHEN** an administrator with `system_config:update` and the current revision sends `{"allow_register": false, "require_student_no": false, "allow_legacy_login": true}` to `PUT /api/admin/system-configs/auth.policy`
- **THEN** the update commits, increments revision, records `operation_log`, bumps `config_public`, and subsequent `GET /api/auth/registration-policy` reflects `allow_legacy_login: true`

#### Scenario: Updating site.basic footer with Markdown link syntax up to 512 characters succeeds
- **WHEN** an administrator with `system_config:update` and the current revision saves `site.basic.footer` such as `Powered by [Rhenium](https://github.com/ThackerayEnoch/Rhenium)` within 512 characters
- **THEN** the API validates and persists the string, increments revision, bumps `config_public`, and exposes it via public site configuration

#### Scenario: Updating an unknown configuration key is rejected with 404
- **WHEN** an administrator sends an update to `PUT /api/admin/system-configs/unknown.key`
- **THEN** the API responds with HTTP 404 (`ErrorCode::ConfigNotFound`)
