## ADDED Requirements

### Requirement: Semantic error codes cover missing system error logs and production monitor routes replace monitor ping
`rhenium_core::ErrorCode` MUST include `ErrorLogNotFound` (HTTP 404, serialized as `ERROR_LOG_NOT_FOUND`) synchronized to `contracts/ts/ErrorCode.ts` and `contracts/openapi.json`. Once the 8 production `rhenium-monitor` routes are mounted under `/api/admin/monitor`, legacy `/api/admin/monitor/ping` MUST be removed from runtime routing and OpenAPI.

#### Scenario: Monitor routes enforce authentication, permission tiers, and OpenAPI security parity
- **WHEN** `rhenium-api` mounts `rhenium-monitor` routes and exports `contracts/openapi.json`
- **THEN** `/api/admin/monitor/ping` is absent from routing and OpenAPI
- **AND** all 8 monitor operations declare `bearer_auth` and `cookie_auth` security requirements, reject anonymous requests with HTTP 401 `AuthUnauthorized`, reject callers lacking `monitor:view` with HTTP 403 `PermForbidden`, and reject `monitor:view`-only callers on `PATCH /api/admin/monitor/errors/{id}/resolve` and `POST /api/admin/monitor/errors/resolve-batch` with HTTP 403 `PermForbidden`

#### Scenario: ErrorLogNotFound maps to HTTP 404
- **WHEN** a monitor handler returns `AppError::biz(ErrorCode::ErrorLogNotFound, ...)`
- **THEN** the response uses HTTP 404 inside the shared `ApiResponse` envelope with `code = "ERROR_LOG_NOT_FOUND"`
