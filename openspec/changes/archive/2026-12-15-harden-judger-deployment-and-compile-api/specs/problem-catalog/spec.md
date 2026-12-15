## ADDED Requirements

### Requirement: Admin checker compile dry-run routes proxy to rhenium-judger behind problem:update authorization
`rhenium-api` MUST expose `POST /api/admin/problems/compile-spj` and `POST /api/admin/problems/compile-interactive` in the `authenticated` tier guarded by `problem:update` and declared in OpenAPI. Each route MUST fail closed with `503` when `JUDGER_INTERNAL_TOKEN` is unset, validate bounded checker code and language, forward with `X-Internal-Token`, and redact upstream internals.

#### Scenario: Authorized problem editor dry-runs SPJ compilation through rhenium-api
- **WHEN** a caller holding `problem:update` submits valid C++ SPJ code (`<= 65_536` bytes, no NUL) and `language = "C++ 17"` to `POST /api/admin/problems/compile-spj` while `JUDGER_INTERNAL_TOKEN` is configured
- **THEN** `rhenium-api` forwards the request to `rhenium-judger`'s `/internal/compile-spj` with `X-Internal-Token` and returns HTTP 200 with `{ ok, compile_output }`

#### Scenario: Caller lacking problem:update or unconfigured internal token is rejected fail-closed
- **WHEN** a user without `problem:update` invokes `POST /api/admin/problems/compile-spj`
- **THEN** the API rejects the request with HTTP 403 before invoking `rhenium-judger`
- **AND** when an authorized caller invokes the route while `JUDGER_INTERNAL_TOKEN` is unset, the API returns HTTP 503 `ErrorCode::ServiceUnavailable` without making an outbound call
