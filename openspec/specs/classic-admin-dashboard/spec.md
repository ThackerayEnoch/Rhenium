# classic-admin-dashboard Specification

## Purpose

Provides authorized administrators with a classic dashboard for Rhenium health, submission activity, stuck submissions, system errors, and administrative audit history.

## Requirements

### Requirement: Dashboard access is limited to monitor viewers
The classic administration dashboard MUST be available only to authenticated users authorized by `monitor:view`, with the server enforcing access to every monitor operation.

#### Scenario: User without monitor permission opens the dashboard
- **WHEN** an authenticated user without `monitor:view` navigates to the dashboard route
- **THEN** the application denies access and does not expose dashboard data

### Requirement: Dashboard presents contract-backed monitoring data
The dashboard MUST fill the available admin content container width without a fixed narrow max-width cap, render trend and distribution charts via modular tree-shaken ECharts (`echarts/core`), prioritize key counts, recent trends, today's distributions, active contests and infrastructure health, and omit third-party remote judging and legacy slots without trustworthy sources.

#### Scenario: Monitor results contain supported and unsupported legacy metrics
- **WHEN** the dashboard receives overview and system-health responses with measured values and a missing measurement for a contract-backed metric
- **THEN** it displays the measured contract-backed metrics and the stuck-submission aggregate across the full admin container width
- **AND** it omits legacy metric slots without a data source and third-party remote judging items
- **AND** it renders missing chart measurements as gaps without substituting zero and keeps missing summary metrics visible as unavailable

#### Scenario: Overview and system health succeed
- **WHEN** the dashboard receives overview and system-health responses
- **THEN** it shows source-backed counts, a rolling hourly ECharts line trend, local-day ECharts verdict and language bar distributions, active contests and component health
- **AND** no third-party judge section, blank legacy metric positions or mock values are rendered

#### Scenario: Zero results, missing measurements and partial errors are distinct
- **WHEN** overview contains a measured zero and an unavailable queue count while one health component fails
- **THEN** the page shows zero for the measured count, an unavailable message for the missing value and a fault state for the failed component
- **AND** healthy components and successful panels remain visible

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

### Requirement: Dashboard preserves independent refresh and accessible diagnostics
Each resource MUST show its own load, retry and stale state. Modular ECharts instances MUST react to theme changes and container resizes, dispose cleanly on unmount, tabular toggle, or permission loss, and preserve keyboard-accessible tabular views at 1440px and 390px in light and dark mode without horizontal overflow.

#### Scenario: A refresh fails after the dashboard loaded
- **WHEN** a refresh of one resource fails after it has a successful response
- **THEN** its recent authorized values carry a stale label and last received time, its retry refreshes only that resource, and other panels continue to work

#### Scenario: Permission is lost
- **WHEN** a monitor request is denied after the page previously loaded
- **THEN** protected dashboard data is cleared, active ECharts instances are disposed, and denied access is signaled

#### Scenario: Operator opens a stuck-submission list
- **WHEN** an authorized operator activates the stuck-count control with Enter or Space
- **THEN** the dashboard loads the existing read-only diagnostics with independent loading, failure, empty and retry states
- **AND** Escape exits the dialog and returns focus to the invoking control

#### Scenario: Operator uses a chart without color or a pointer
- **WHEN** the operator switches to the tabular view or traverses the dashboard by keyboard at 1440px or 390px under either theme
- **THEN** trend and distribution values, series labels, component states, and focus are readable without relying on color
- **AND** switching to tabular view disposes the active ECharts canvas and the page does not require horizontal scrolling or keyboard traps
