## ADDED Requirements

### Requirement: Authorized empty rejudge batches succeed and are audited

`POST /api/admin/rejudge` MUST return HTTP 200 with `total_count: 0` and `failed_count: 0` when an authorized problem, contest, contest-problem, or stuck scope matches no submissions. The API MUST check scope permissions and required resource existence and audit `total_count: 0`. A missing single submission MUST return HTTP 404 `SUBMISSION_NOT_FOUND`. The 5,000-row cap still applies.

#### Scenario: A problem has contest submissions and practice submissions are requested

- **WHEN** an authorized operator requests a problem rejudge with `include_contest: false` for an existing problem that has only contest submissions
- **THEN** the response is HTTP 200 with zero counts, the operation log records zero matched submissions, and the API changes no submissions and dispatches no tasks

#### Scenario: An empty selection cannot bypass access or existence checks

- **WHEN** the requested problem or contest does not exist, the actor cannot rejudge the requested scope, or the requested single submission does not exist
- **THEN** the API returns the applicable resource HTTP 404 or authorization HTTP 403
