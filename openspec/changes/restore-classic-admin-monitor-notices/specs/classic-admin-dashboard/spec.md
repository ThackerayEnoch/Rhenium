# Spec Delta

## Purpose

Provides authorized administrators with a classic dashboard for Rhenium health, submission activity, stuck submissions, system errors, and administrative audit history.

## ADDED Requirements

### Requirement: Dashboard access is limited to monitor viewers
The classic administration dashboard MUST be available only to authenticated users authorized by `monitor:view`, with the server enforcing access to every monitor operation.

#### Scenario: User without monitor permission opens the dashboard
- **WHEN** an authenticated user without `monitor:view` navigates to the dashboard route
- **THEN** the application denies access and does not expose dashboard data

### Requirement: Dashboard presents contract-backed monitoring data
The dashboard MUST render overview and system-health values from Rhenium monitor operations, show the stuck-submission aggregate in the approved queue-card row, and retain other legacy metric positions without corresponding contract data as empty regions.

#### Scenario: Monitor results contain supported and unsupported legacy metrics
- **WHEN** the dashboard receives overview and system-health responses
- **THEN** supported metrics and the stuck-submission aggregate appear in their approved regions and unavailable legacy metrics remain blank

### Requirement: Dashboard displays stuck submissions and error-log details
Users with `monitor:view` MUST be able to inspect recent cursor-paged system error summaries and open an error detail containing the returned context.

#### Scenario: Viewer opens an error detail
- **WHEN** a monitor viewer opens a returned error row
- **THEN** the selected error detail is shown without exposing detail fields in the summary table

### Requirement: Dashboard provides filtered operation audit history
The dashboard MUST show the recent operation-history page returned by the cursor-paginated audit endpoint in the legacy timeline region.

#### Scenario: Dashboard receives an operation-history page
- **WHEN** the audit endpoint returns recent operation entries
- **THEN** the timeline shows those entries using their returned summary, operation type, actor, and timestamp values
