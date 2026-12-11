# API Semantics Delta Specification

## ADDED Requirements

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
