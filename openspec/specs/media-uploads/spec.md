# media-uploads Specification

## Purpose

Define validated local-disk image upload endpoints for user avatars, issue attachments, and site assets, plus safe read-only image serving.

## Requirements

### Requirement: StoragePaths supports categorized avatar uploads alongside existing categories
`UploadCategory` in `rhenium-infra` MUST include `Avatar` (`"avatar"`, stored under `<data_dir>/upload/avatar`) and `StoragePaths::ensure_base_dirs()` MUST create the `upload/avatar` directory.

#### Scenario: Storage layout creates avatar upload directory
- **WHEN** `StoragePaths::ensure_base_dirs()` runs on a fresh data root
- **THEN** `<root>/upload/avatar` is created alongside `site`, `problem`, `contest`, and `issue`

### Requirement: Image upload endpoints validate magic bytes, size limits, permissions, and UUID naming
`POST /api/users/me/avatar`, `POST /api/uploads/issue`, and `POST /api/admin/uploads/site` (requiring `system_config:update` or `notice:manage`) MUST validate images via `StoragePaths::validate_image_upload`, store UUID filenames under the category directory, and return `/api/uploads/{category}/{filename}`. Avatar upload MUST update `avatar_url`, invalidate `UserProfile`, and best-effort remove prior local avatars; site upload MUST log `operation_log`.

#### Scenario: Uploading a spoofed or oversized image fails validation
- **WHEN** an authenticated user uploads a non-image payload disguised as `.png` or a file exceeding `storage.max_image_bytes` to `POST /api/users/me/avatar`
- **THEN** the API rejects the upload with HTTP 400 (`ErrorCode::ValidationFailed`) or HTTP 413 without modifying `user_account.avatar_url` or leaving a stored file

#### Scenario: Valid avatar upload updates user profile and invalidates cache
- **WHEN** an authenticated user uploads a valid PNG to `POST /api/users/me/avatar`
- **THEN** the image is written to `<data_dir>/upload/avatar/<uuid>.png`, `user_account.avatar_url` is updated to `/api/uploads/avatar/<uuid>.png`, and `RedisKey::UserProfile(user_id)` is invalidated

### Requirement: Public media serving prevents path traversal and enforces nosniff headers
`GET /api/uploads/{category}/{filename}` MUST validate `category` via `UploadCategory::parse`, resolve the file strictly through `resolve_existing_file_within` (rejecting traversal/symlinks with HTTP 400 `ErrorCode::FilePathInvalid` and missing files with HTTP 404 `ErrorCode::FileNotFound`), and serve image bytes with the verified `Content-Type` and `X-Content-Type-Options: nosniff`.

#### Scenario: Path traversal attempt is rejected before disk read
- **WHEN** a client requests `GET /api/uploads/avatar/..%2Fsecret.txt` or an unknown category
- **THEN** the API rejects the request with HTTP 400 (`ErrorCode::FilePathInvalid`)

### Requirement: Avatar and issue image admission follows the corresponding global control

`POST /api/users/me/avatar` and `POST /api/uploads/issue` MUST enforce their feature policies before storing a file. When `allow_avatar_upload` is closed, committed privileged roles (`sysadmin`, `admin`, `problem_editor`, `teacher`) MUST be exempt, while non-exempt roles (`collaborator`, `user`) MUST fail with 403 `FeatureDisabled` before disk write; in-transaction checks validate session epoch before policy. Issue uploads reject every role during closure.

#### Scenario: Either otherwise valid image upload is disabled
- **WHEN** a `collaborator` or `user` uploads a valid avatar while `allow_avatar_upload` is `false`, or any signed-in caller uploads an issue image while `allow_issue_feedback` is `false`
- **THEN** the API returns 403 `FeatureDisabled` without writing a file, removing a prior file, changing a database reference or invalidating profile data
- **AND** previously stored images remain accessible to authorized readers

#### Scenario: Privileged role uploads avatar while global avatar upload is disabled and concurrent changes roll back cleanly
- **WHEN** a `sysadmin`, `admin`, `problem_editor`, `teacher`, or mixed-role account uploads a valid avatar via `POST /api/users/me/avatar` while `allow_avatar_upload` is `false`
- **THEN** the upload succeeds, updates `user_account.avatar_url`, and invalidates `UserProfile` cache
- **AND** if real RBAC demotion (advancing `user_session`) commits before the avatar row lock and Step A `tx_check::actor` re-check, the upload fails with 401 `AuthTokenExpired`; if `allow_avatar_upload` flips to `false` before Step B reads committed policy on a valid `collaborator` or `user` session, the upload fails with 403 `FeatureDisabled` — in both rollback paths the newly written temp file is deleted, prior avatar file and DB reference stay unchanged, and no upload-caused `user_profile` epoch increment occurs; a policy closure committed after Step B admits an upload does not retroactively abort it, and the next non-exempt upload fails with 403 `FeatureDisabled` and zero disk write

#### Scenario: Moderator tries to attach a new image during feedback closure
- **WHEN** an issue moderator, teacher, or sysadmin attempts an issue attachment upload while feedback is closed
- **THEN** the API returns 403 `FeatureDisabled` without storing a new attachment
