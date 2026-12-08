# API Semantics Delta Specification

## MODIFIED Requirements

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
