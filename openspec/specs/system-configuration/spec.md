# system-configuration Specification

## Purpose

Define public site-configuration delivery and strictly validated administrative management of dynamic `system_config` records.

## Requirements

### Requirement: Public system configuration endpoint returns only public keys through cache
`GET /api/system/config` MUST run behind the global login wall (`authenticated` tier), return only `system_config` rows with `is_public = TRUE` keyed by configuration key, and load the shared payload through `CacheClient::get_or_load_locked` keyed by the authoritative `config_public` epoch.

#### Scenario: Non-public configuration keys are omitted from public response
- **WHEN** an authenticated caller requests `GET /api/system/config`
- **THEN** only rows where `is_public = TRUE` are included, private configuration entries are omitted, and the shared payload is loaded under the distributed lock for the current `config_public` epoch

### Requirement: Unauthenticated clients can read public site branding for auth pages
`GET /api/auth/site-info` MUST run on the public auth tier with `Cache-Control: no-store` and return only `{ site_name, subtitle }` from `site.basic` when `is_public = TRUE` (returning nulls when absent or private), without exposing banners, private configuration, or weakening the login wall on `/api/system/config`.

#### Scenario: Anonymous login page fetches public site branding
- **WHEN** an unauthenticated caller requests `GET /api/auth/site-info`
- **THEN** it returns the trimmed public `site_name` and `subtitle` when `site.basic` has `is_public = TRUE`, or null fields when `site.basic` is private or missing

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

### Requirement: Managed configuration saves detect stale revisions

Every write to `site.basic`, `home.banners`, `auth.policy` or `site.features` MUST supply the current revision for that key as `expected_revision` in the PUT JSON body. Revisions are server-issued canonical positive decimal strings within signed 64-bit range. Saving a key MUST preserve other rows and omitted metadata. Other pre-existing keys continue to accept requests without a revision.

#### Scenario: Two editors save with the same revision
- **WHEN** two authorized requests for one key use the same revision
- **THEN** at most one commits and the stale request returns 409 `ConfigRevisionConflict` without changing the configuration, revision, cache epoch or cache entries, or recording a configuration update audit

#### Scenario: A request omits the revision or sends an invalid one
- **WHEN** an authorized request for an existing managed key omits `expected_revision` or supplies a malformed value
- **THEN** it returns 400 `ValidationFailed` without changing the configuration, revision, cache epoch or cache entries, or recording a configuration update audit

### Requirement: Configuration revision access follows independent read and write permissions

The management GET MUST provide the revision with each row only to callers with `system_config:view`. PUT MUST require `system_config:update` and the applicable version precondition. For managed keys, a write-only caller MUST receive only a success receipt containing the key. A failed revision check MUST NOT expose current configuration data, metadata or revisions.

#### Scenario: Read-only caller can read revisions but cannot write
- **WHEN** a caller holding only `system_config:view` lists configurations and then sends a valid PUT
- **THEN** the GET returns the values and revisions and the PUT returns 403 without saving

#### Scenario: Write-only caller uses a version received for the authorized write
- **WHEN** a caller holding only `system_config:update` attempts the management GET and then submits a PUT for a managed key with its current revision supplied by an authorized reader
- **THEN** the GET returns 403 and the PUT succeeds with a receipt containing only the key
- **AND** missing or stale versions do not grant the caller access to the current version or configuration data

#### Scenario: A caller with both permissions saves a revision obtained by key
- **WHEN** a caller with both permissions reads a managed row and submits that row's revision as `expected_revision` in its PUT
- **THEN** the valid write succeeds only if the revision is still current
- **AND** a subsequent authorized GET shows the committed value and incremented revision

### Requirement: Authenticated clients can read effective self-service controls

`GET /api/system/feature-policy` MUST require a normal authenticated session and return only the four effective booleans, with `Cache-Control: no-store`. The private `site.features` row MUST be omitted from the existing public configuration response and administrative updates MUST reject attempts to publish it.

#### Scenario: An old installation lacks a newly introduced control
- **WHEN** the policy row or an individual flag is missing
- **THEN** that flag is enabled by default and any other configured flags keep their explicit values

#### Scenario: A required flag is invalid or unreadable
- **WHEN** a required policy cannot be read or contains a malformed value
- **THEN** the affected operation returns sanitized 503 `ServiceUnavailable` before its first business write

### Requirement: A policy change applies to subsequent admissions across instances

Policy MUST be enforced from committed state on every instance. While `ProfileUpdate` or `AvatarUpload` is closed (`false`), committed privileged roles (`sysadmin`, `admin`, `problem_editor`, `teacher`) MUST be exempt, while non-exempt roles (`collaborator`, `user`, unknown) MUST get 403 `FeatureDisabled` before side effects; reopening restores normal permissions. `Submission` and `IssueFeedback` apply to all roles.

#### Scenario: Privileged roles bypass disabled profile update while collaborator and user are blocked
- **WHEN** `site.features.allow_profile_update` is closed (`false`) and later reopened (`true`)
- **THEN** during closure `PUT /api/users/me` succeeds for `sysadmin`, `admin`, `problem_editor`, `teacher`, and mixed-role accounts (while still enforcing `user:update:nickname` and password/admin boundaries), whereas `collaborator` and `user` accounts receive 403 `FeatureDisabled` (`feature = "profile_update"`) without DB writes
- **AND** after reopening, all roles are governed by their normal permissions and validation rules

#### Scenario: A different API instance receives requests after close and reopen
- **WHEN** one instance closes a feature successfully and a non-exempt authorized request is then admitted at another instance
- **THEN** the second instance rejects the request without any action side effects
- **AND** a later request admitted after reopening is governed by the previously applicable permission and validation rules
