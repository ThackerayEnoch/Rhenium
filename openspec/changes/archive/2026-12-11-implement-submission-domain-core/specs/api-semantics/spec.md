## ADDED Requirements

### Requirement: Production submission and rejudge routes replace legacy submission ping and remove internal queue schemas from OpenAPI
Once real `rhenium-submission` route factories are mounted in `rhenium-api` (`/api/submissions`, `/api/submissions/{id}`, `/api/submissions/{id}/status`, `POST /api/submissions`, `POST /api/admin/rejudge`), legacy `/api/submission/ping` and internal `JudgeTaskMessage` MUST be removed from runtime routing, `contracts/openapi.json`, and `contracts/ts/`. `JudgeStatus` MUST expose its integer schema in OpenAPI for submission DTOs.

#### Scenario: Submission routes enforce auth and permission boundaries matching OpenAPI security metadata
- **WHEN** `rhenium-api` mounts `rhenium-submission` factories and exports `contracts/openapi.json`
- **THEN** `/api/submission/ping` and `JudgeTaskMessage` are absent, `POST /api/submissions` and `POST /api/admin/rejudge` declare `bearer_auth`/`cookie_auth` and reject anonymous requests with HTTP 401
- **AND** `POST /api/admin/rejudge` rejects callers lacking `judge:rejudge` with HTTP 403 `PermForbidden` before database pool extraction
