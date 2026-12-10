# Spec Delta

## ADDED Requirements

### Requirement: Semantic error codes cover missing system config keys and duplicate notice titles
`rhenium_core::ErrorCode` MUST include `ConfigNotFound` (mapped to HTTP 404) and `NoticeAlreadyExists` (mapped to HTTP 409), serialized in `SCREAMING_SNAKE_CASE` and synchronized to `contracts/ts/ErrorCode.ts` and `contracts/openapi.json`.

#### Scenario: ConfigNotFound and NoticeAlreadyExists map to 404 and 409
- **WHEN** handlers return `AppError::biz(ErrorCode::ConfigNotFound, ...)` or `AppError::biz(ErrorCode::NoticeAlreadyExists, ...)`
- **THEN** responses use HTTP 404 and HTTP 409 respectively inside the shared `ApiResponse` envelope

### Requirement: Multipart image upload routes enforce storage image limits without relaxing standard JSON body limits
Standard API tiers (`public`, `optional_auth`, `authenticated`, `admin_monitor`) MUST remain bounded by `http.max_body_bytes`, while dedicated authenticated image upload routes MUST enforce `storage.max_image_bytes` (plus bounded multipart framing overhead) so valid configured image uploads succeed without weakening JSON DoS protection.

#### Scenario: Standard route rejects payload above http.max_body_bytes while upload route accepts up to storage limit
- **WHEN** `http.max_body_bytes` is smaller than `storage.max_image_bytes` and requests carry payloads between those two limits
- **THEN** standard routes reject the payload with HTTP 413 while authenticated upload routes accept payloads within the upload limit and reject payloads exceeding it with HTTP 413
