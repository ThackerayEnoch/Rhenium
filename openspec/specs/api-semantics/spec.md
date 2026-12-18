# API Semantics

## Purpose

Define the observable response envelope and authentication behavior that API clients may rely on. This specification describes intended HTTP behavior, not every current implementation detail.

## Requirements

### Requirement: API responses use a consistent envelope

Successful and application-error responses MUST use the shared `code`, `message`, `data`, and `trace_id` envelope. Application errors use their mapped HTTP status; internal error details are not disclosed to clients.

#### Scenario: Successful API response
- **WHEN** a documented API operation succeeds
- **THEN** the response contains the shared envelope and an `OK` code
- **AND** its HTTP status is 200

#### Scenario: Application error response
- **WHEN** an operation returns a business error
- **THEN** the response contains the corresponding error code and mapped HTTP status
- **AND** internal diagnostic details are not returned to the client

### Requirement: Protected API operations require a valid authenticated session

All business API operations and `/api-docs/openapi.json` MUST require a valid authenticated session before their handler executes, and admin routes MUST enforce their declared permission guard. Only `GET /health` and `POST /api/auth/{login,register,logout}` stay public. OpenAPI MUST declare `bearer_auth` and `cookie_auth` for every protected endpoint.

#### Scenario: Protected request has no usable token
- **WHEN** a client requests any non-auth endpoint (including `/api/problems`, `/api/submissions`, `/api/contests`, `/api/notices`, `/api/system/config`, `/api/users/rank`, `/api/admin/monitor/*`, or `/api-docs/openapi.json`) without a usable bearer or supported cookie token
- **THEN** the operation is not executed
- **AND** the client receives HTTP 401 with `ErrorCode::AuthUnauthorized` in the shared envelope

#### Scenario: Protected request has a valid session
- **WHEN** a client requests a protected endpoint with a token resolving to a valid session
- **THEN** the session is made available to the operation

#### Scenario: Admin request lacks required permission
- **WHEN** a client requests `/api/admin/monitor/*` with a valid session that lacks `monitor:view` (and is not `sysadmin`)
- **THEN** the operation is not executed
- **AND** the client receives HTTP 403 with `ErrorCode::PermForbidden` in the shared envelope

#### Scenario: OpenAPI security metadata matches runtime protection
- **WHEN** `contracts/openapi.json` is generated from `rhenium-api`
- **THEN** `components.securitySchemes` declares `bearer_auth` (HTTP bearer) and `cookie_auth` (cookie `Authorization`)
- **AND** every operation except `POST /api/auth/login`, `POST /api/auth/register`, and `POST /api/auth/logout` declares `bearer_auth` and `cookie_auth` without an empty anonymous alternative

### Requirement: Public health and discovery endpoints do not require an end-user session

Only `/health` and explicit authentication entrypoints (`POST /api/auth/login`, `POST /api/auth/register`, `POST /api/auth/logout`) MUST be available without an end-user session.

#### Scenario: Anonymous client checks public endpoints
- **WHEN** an unauthenticated client requests `GET /health` or invokes `POST /api/auth/login`, `POST /api/auth/register`, or `POST /api/auth/logout`
- **THEN** the request is not rejected solely for lacking an end-user token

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

### Requirement: Semantic error codes cover duplicate problems and missing or duplicate tags
`rhenium_core::ErrorCode` MUST include `ProblemAlreadyExists` (HTTP 409), `TagNotFound` (HTTP 404), and `TagAlreadyExists` (HTTP 409), serialized in `SCREAMING_SNAKE_CASE` and synchronized to `contracts/ts/ErrorCode.ts` and `contracts/openapi.json`.

#### Scenario: Problem and tag error codes map to 404 and 409
- **WHEN** handlers return `ProblemAlreadyExists`, `TagNotFound`, or `TagAlreadyExists`
- **THEN** responses use HTTP 409, 404, and 409 respectively inside the shared `ApiResponse` envelope

### Requirement: Testcase archive upload routes enforce storage testcase limits without relaxing JSON or image limits
`rhenium-api` MUST isolate testcase upload routes in an `authenticated_testcase_uploads` tier bounded by `storage.max_testcase_archive_bytes` (plus 256 KiB multipart framing overhead) while keeping standard routes bounded by `http.max_body_bytes` and image upload routes bounded by `storage.max_image_bytes`. Legacy `/api/problem/ping` and `ProblemSummaryDto` MUST be removed once real problem routes are mounted.

#### Scenario: Three-tier body limits isolate JSON, image upload, and testcase upload payloads
- **WHEN** `http.max_body_bytes < storage.max_image_bytes < storage.max_testcase_archive_bytes`
- **THEN** standard routes enforce `http.max_body_bytes`, image upload routes enforce `storage.max_image_bytes + 256 KiB`, and testcase upload routes enforce `storage.max_testcase_archive_bytes + 256 KiB`, returning HTTP 413 on excess

### Requirement: Semantic error codes cover contest access denial, missing contest announcements, and missing clarifications
`rhenium_core::ErrorCode` MUST include `ContestAccessDenied` (HTTP 403), `ContestNotificationNotFound` (HTTP 404), and `ClarificationNotFound` (HTTP 404), serialized in `SCREAMING_SNAKE_CASE` and synchronized to `contracts/ts/ErrorCode.ts` and `contracts/openapi.json`. Once production contest routes are mounted in `rhenium-api`, legacy `/api/contest/ping` and `ContestSummaryDto` MUST be removed.

#### Scenario: Contest domain error codes map to 403 and 404
- **WHEN** handlers return `ContestAccessDenied`, `ContestNotificationNotFound`, or `ClarificationNotFound`
- **THEN** responses use HTTP 403, 404, and 404 respectively inside the shared `ApiResponse` envelope

### Requirement: Production submission and rejudge routes replace legacy submission ping and remove internal queue schemas from OpenAPI
Once real `rhenium-submission` route factories are mounted in `rhenium-api` (`/api/submissions`, `/api/submissions/{id}`, `/api/submissions/{id}/status`, `POST /api/submissions`, `POST /api/admin/rejudge`), legacy `/api/submission/ping` and internal `JudgeTaskMessage` MUST be removed from runtime routing, `contracts/openapi.json`, and `contracts/ts/`. `JudgeStatus` MUST expose its integer schema in OpenAPI for submission DTOs.

#### Scenario: Submission routes enforce auth and permission boundaries matching OpenAPI security metadata
- **WHEN** `rhenium-api` mounts `rhenium-submission` factories and exports `contracts/openapi.json`
- **THEN** `/api/submission/ping` and `JudgeTaskMessage` are absent, `POST /api/submissions` and `POST /api/admin/rejudge` declare `bearer_auth`/`cookie_auth` and reject anonymous requests with HTTP 401
- **AND** `POST /api/admin/rejudge` rejects callers lacking `judge:rejudge` with HTTP 403 `PermForbidden` before database pool extraction

### Requirement: Semantic error codes cover missing system error logs and production monitor routes replace monitor ping
`rhenium_core::ErrorCode` MUST include `ErrorLogNotFound` (HTTP 404, serialized as `ERROR_LOG_NOT_FOUND`) synchronized to `contracts/ts/ErrorCode.ts` and `contracts/openapi.json`. Once the 8 production `rhenium-monitor` routes are mounted under `/api/admin/monitor`, legacy `/api/admin/monitor/ping` MUST be removed from runtime routing and OpenAPI.

#### Scenario: Monitor routes enforce authentication, permission tiers, and OpenAPI security parity
- **WHEN** `rhenium-api` mounts `rhenium-monitor` routes and exports `contracts/openapi.json`
- **THEN** `/api/admin/monitor/ping` is absent from routing and OpenAPI
- **AND** all 8 monitor operations declare `bearer_auth` and `cookie_auth` security requirements, reject anonymous requests with HTTP 401 `AuthUnauthorized`, reject callers lacking `monitor:view` with HTTP 403 `PermForbidden`, and reject `monitor:view`-only callers on `PATCH /api/admin/monitor/errors/{id}/resolve` and `POST /api/admin/monitor/errors/resolve-batch` with HTTP 403 `PermForbidden`

#### Scenario: ErrorLogNotFound maps to HTTP 404
- **WHEN** a monitor handler returns `AppError::biz(ErrorCode::ErrorLogNotFound, ...)`
- **THEN** the response uses HTTP 404 inside the shared `ApiResponse` envelope with `code = "ERROR_LOG_NOT_FOUND"`

## Implementation and verification note

The generated OpenAPI document (`contracts/openapi.json`) declares `bearer_auth` and `cookie_auth` security schemes and operation-level security requirements matching runtime protection for `/api/submission/ping` and `/api/admin/monitor/ping`. The current `/internal/compile-*` judger handlers are placeholders and are intentionally outside this end-user API specification; they are not approved for production use.
