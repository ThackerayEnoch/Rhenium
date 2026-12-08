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

Operations designated as protected MUST require a valid session before their handler executes, and admin/RBAC-scoped operations MUST additionally enforce their declared permission guard. The API router MUST organize routes into explicit `public`, `optional_auth`, `authenticated`, and `admin` tiers, and OpenAPI MUST declare matching security schemes (`bearer_auth` and `cookie_auth`) and operation-level security requirements for protected endpoints.

#### Scenario: Protected request has no usable token
- **WHEN** a client requests a protected operation (`/api/submission/*` or `/api/admin/monitor/*`) without a usable bearer or supported cookie token
- **THEN** the operation is not executed
- **AND** the client receives HTTP 401 with `ErrorCode::AuthUnauthorized` in the shared envelope

#### Scenario: Protected request has a valid session
- **WHEN** a client requests `/api/submission/*` with a token resolving to a valid session
- **THEN** the session is made available to the operation

#### Scenario: Admin request lacks required permission
- **WHEN** a client requests `/api/admin/monitor/*` with a valid session that lacks `monitor:view` (and is not `sysadmin`)
- **THEN** the operation is not executed
- **AND** the client receives HTTP 403 with `ErrorCode::PermForbidden` in the shared envelope

#### Scenario: OpenAPI security metadata matches runtime protection
- **WHEN** `contracts/openapi.json` is generated from `rhenium-api`
- **THEN** `components.securitySchemes` declares `bearer_auth` (HTTP bearer) and `cookie_auth` (cookie `Authorization`)
- **AND** `/api/submission/ping` and `/api/admin/monitor/ping` declare those security requirements while public endpoints do not

### Requirement: Public health and discovery endpoints do not require an end-user session

The health endpoint, OpenAPI document endpoint, and explicitly documented public module ping operations MUST be available without an end-user session. This requirement does not make future business routes public by default.

#### Scenario: Anonymous client checks public endpoints
- **WHEN** an unauthenticated client requests a documented public health, discovery, or module-ping endpoint
- **THEN** the request is not rejected solely for lacking an end-user token

## Implementation and verification note

The generated OpenAPI document (`contracts/openapi.json`) declares `bearer_auth` and `cookie_auth` security schemes and operation-level security requirements matching runtime protection for `/api/submission/ping` and `/api/admin/monitor/ping`. The current `/internal/compile-*` judger handlers are placeholders and are intentionally outside this end-user API specification; they are not approved for production use.
