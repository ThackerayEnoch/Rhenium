# Design

## Context

The API loads `FixedInitialPassword` from the environment and shares its policy checks across administrative imports and resets. Authenticated administration routes already reject restricted first-password sessions and use operation-specific permission middleware.

## Goals and scope

Accept any fixed value that passes the existing password validator. Expose the configured value on explicit request by an authorized operator. Keep the existing account update and import behavior, stored credentials, and deployment wiring.

## Decisions

- Remove the extra suffix check from configuration parsing. Import, reset, and reveal use the same resolver to validate the active policy and return `INITIAL_PASSWORD_MODE_UNAVAILABLE` for absent or invalid values.
- Mount the read in the authenticated admin router under the same `user:update` gate as account updates. The handler checks that permission again. The authenticated router excludes restricted first-password sessions before permission evaluation.
- Return the configured value only through the dedicated response DTO with `Cache-Control: no-store`. The DTO omits `Debug`. The read uses no account identifier, opens no business database transaction, and writes no audit record.
- Source the HTTP TypeScript type from the generated OpenAPI contract. The Classic dialog holds the value only while displaying it and invalidates in-flight reveal results when the dialog clears it. Copy is a separate explicit action.
- No migration is required. Rolling back removes the reveal route and restores the previous suffix requirement. A configured value that lacks a terminal period would become unavailable on rollback.

## Risks

An authorized operator can see and copy a value shared by accounts awaiting their first change. Session restrictions, the permission gate, cache controls, and transient dialog state limit exposure within the application. Hiding the dialog cannot retract a value copied outside it.
