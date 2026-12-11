# API Semantics Delta Specification

## ADDED Requirements

### Requirement: Semantic error codes cover contest access denial, missing contest announcements, and missing clarifications
`rhenium_core::ErrorCode` MUST include `ContestAccessDenied` (HTTP 403), `ContestNotificationNotFound` (HTTP 404), and `ClarificationNotFound` (HTTP 404), serialized in `SCREAMING_SNAKE_CASE` and synchronized to `contracts/ts/ErrorCode.ts` and `contracts/openapi.json`. Once production contest routes are mounted in `rhenium-api`, legacy `/api/contest/ping` and `ContestSummaryDto` MUST be removed.

#### Scenario: Contest domain error codes map to 403 and 404
- **WHEN** handlers return `ContestAccessDenied`, `ContestNotificationNotFound`, or `ClarificationNotFound`
- **THEN** responses use HTTP 403, 404, and 404 respectively inside the shared `ApiResponse` envelope
