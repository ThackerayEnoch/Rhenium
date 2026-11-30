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

Operations designated as protected MUST require a valid session before their handler executes. The current protected route groups are `/api/submission/*` and `/api/admin/monitor/*`; future operations must explicitly declare their intended access policy.

#### Scenario: Protected request has no usable token
- **WHEN** a client requests a protected operation without a usable bearer or supported cookie token
- **THEN** the operation is not executed
- **AND** the client receives an unauthorized response in the shared envelope

#### Scenario: Protected request has a valid session
- **WHEN** a client requests a protected operation with a token resolving to a valid session
- **THEN** the session is made available to the operation

### Requirement: Public health and discovery endpoints do not require an end-user session

The health endpoint, OpenAPI document endpoint, and explicitly documented public module ping operations MUST be available without an end-user session. This requirement does not make future business routes public by default.

#### Scenario: Anonymous client checks public endpoints
- **WHEN** an unauthenticated client requests a documented public health, discovery, or module-ping endpoint
- **THEN** the request is not rejected solely for lacking an end-user token

## Implementation and verification note

The current generated OpenAPI document does not declare security schemes or security requirements for the submission and admin-monitor ping operations, although the runtime router protects those groups. This is a known contract mismatch, not intended behavior. Update the OpenAPI annotations and regenerate the contract in a separately reviewed API-contract change before claiming runtime and OpenAPI security parity. The current `/internal/compile-*` judger handlers are placeholders and are intentionally outside this end-user API specification; they are not approved for production use.
