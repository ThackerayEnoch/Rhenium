# system-configuration Specification

## Purpose

Define public site-configuration delivery and strictly validated administrative management of dynamic `system_config` records.

## Requirements

### Requirement: Public system configuration endpoint returns only public keys through cache
`GET /api/system/config` MUST run behind the global login wall (`authenticated` tier), return only `system_config` rows with `is_public = TRUE` keyed by configuration key, and load the shared payload through `CacheClient::get_or_load_locked` keyed by the authoritative `config_public` epoch.

#### Scenario: Non-public configuration keys are omitted from public response
- **WHEN** an authenticated caller requests `GET /api/system/config`
- **THEN** only rows where `is_public = TRUE` are included, private configuration entries are omitted, and the shared payload is loaded under the distributed lock for the current `config_public` epoch

### Requirement: Administrative system configuration updates require permission, validate known schemas, audit, and invalidate cache
`GET /api/admin/system-configs` MUST require `system_config:view` and return all rows. `PUT /api/admin/system-configs/{key}` MUST require `system_config:update`, update only pre-existing keys (`404 ConfigNotFound`), enforce strict schema validation for `site.basic`, `auth.policy`, and `home.banners` (`400 ValidationFailed`), record `operation_log` and bump `cache_epoch(config_public)` in the same transaction, and invalidate `RedisKey::SystemConfigPublic` post-commit.

#### Scenario: Updating auth.policy with malformed JSON schema is rejected
- **WHEN** an administrator with `system_config:update` sends `{"allow_register": "yes"}` to `PUT /api/admin/system-configs/auth.policy`
- **THEN** the API rejects the update with HTTP 400 (`ErrorCode::ValidationFailed`) and leaves `system_config` and `cache_epoch` unchanged

#### Scenario: Updating an unknown configuration key is rejected with 404
- **WHEN** an administrator sends an update to `PUT /api/admin/system-configs/unknown.key`
- **THEN** the API responds with HTTP 404 (`ErrorCode::ConfigNotFound`)
