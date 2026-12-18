## MODIFIED Requirements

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
