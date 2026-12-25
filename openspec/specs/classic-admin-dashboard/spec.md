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
The dashboard MUST fill the admin container width in a PrimeVue Aura + TailwindCSS + modular `echarts/core` 4-row layout without displaying「本地日」or「上次收到」headers, integrating site-scale counts into Row 1 KPI cards, pairing the 24h trend with a `SelectButton`-switched distribution card, showing neutral health tiles alongside active contests, keeping balanced heights, and omitting third-party remote judging or mock slots.

#### Scenario: Monitor results contain supported and unsupported legacy metrics
- **WHEN** the dashboard receives overview and system-health responses with measured values and a missing measurement for a contract-backed metric
- **THEN** it displays the measured contract-backed metrics (including site-scale counts and stuck-submission aggregate) across the full admin container width without rendering「本地日」or「上次收到」
- **AND** it omits legacy metric slots without a data source and third-party remote judging items
- **AND** it renders missing chart measurements as gaps without substituting zero and keeps missing summary metrics visible as unavailable

#### Scenario: Overview and system health succeed
- **WHEN** the dashboard receives overview and system-health responses
- **THEN** it shows unified Aura Row 1 KPI cards (today's submissions & AC rate, queue & judgers, site scale, running posture), Row 2 modular ECharts 24h trend and `SelectButton`-switched today's verdict/language distributions, Row 3 neutral component health tiles with inline expandable details and scrollable active contests, and Row 4 fixed-height error log and audit timeline
- **AND** no third-party judge section, orphan collapsed scale block, blank legacy metric positions or mock values are rendered

#### Scenario: Zero results, missing measurements and partial errors are distinct
- **WHEN** overview contains a measured zero and an unavailable queue count while one health component fails
- **THEN** the page shows zero for the measured count, an unavailable message for the missing value and a fault state for the failed component
- **AND** healthy components and successful panels remain visible

### Requirement: Dashboard displays stuck submissions and error-log details
Users with `monitor:view` MUST be able to inspect up to 50 recent system error summaries inside a fixed-height internal vertical scroll container and open an error detail dialog. Users who also hold `monitor:manage` MUST be able to resolve or reopen an error log from list and detail views with immutable state updates, per-ID single-flight locking, stale-GET invalidation, and lifecycle generation checks so delayed reads or detail switches never overwrite newer state.

#### Scenario: Viewer opens an error detail
- **WHEN** a monitor viewer inspects an error-log feed (including 55 entries or fewer than 50 entries)
- **THEN** at most the first 50 unique entries are rendered (preserving all entries when under 50, excluding the 51st+), scrolling the fixed-height internal container reaches the 50th entry and opens its detail dialog without exposing detail fields in the summary list or stretching surrounding dashboard height

#### Scenario: Authorized manager resolves or reopens an error log safely under concurrent GETs, detail switches, or revocation
- **WHEN** an operator holding `monitor:manage` clicks「标记已解决」or「标为未解决」on an error row or inside the error detail dialog
- **THEN** same-ID double-clicks send strictly one `PATCH /api/admin/monitor/errors/{id}/resolve`, success immutably updates the matching list entry and current same-ID detail, invalidates any older in-flight GETs (`overview`, `errors`, `operations`, and active same-ID `errorDetail`), and forces fresh reloads so delayed pre-PATCH GETs cannot revert list, detail, unresolved count, or operation logs
- **AND** switching detail `A -> B` during A's PATCH does not pollute B, PATCH failure does not fake success, losing permission or unmounting discards late responses without backfilling, and a `monitor:view`-only user sees no resolve controls

### Requirement: Dashboard provides filtered operation audit history
The dashboard MUST display up to 50 recent operation-history entries from the cursor-paginated audit endpoint inside a fixed-height internal vertical scroll timeline matched to the error-log panel height, displaying the actor's `nickname` (falling back to `username`, then `用户 #<id>`).

#### Scenario: Dashboard receives an operation-history page
- **WHEN** the audit endpoint returns recent operation entries (including 55 entries or fewer than 50 entries)
- **THEN** the timeline renders at most the first 50 unique entries (preserving all entries when under 50, excluding the 51st+) inside its fixed-height vertical scroll container with the 50th entry reachable by scrolling, using their returned summary, operation type, actor `nickname` (with `username` and user-ID fallbacks), and timestamp values

### Requirement: Dashboard preserves independent refresh and accessible diagnostics
Each resource MUST show its own load, retry and stale state independently (without rendering「上次收到」timestamps, keeping `receivedAt` internal and omitting empty shells when healthy). Modular ECharts instances MUST react to theme changes and container resizes, dispose cleanly on unmount, tabular toggle, or permission loss, and preserve keyboard-accessible tabular views at 1440px and 390px in light and dark mode without horizontal overflow.

#### Scenario: A refresh fails after the dashboard loaded
- **WHEN** an initial load fails OR a refresh of one resource fails after it has a successful response
- **THEN** initial failure shows independent retry without a stale label, whereas refresh failure after prior success retains recent authorized values and displays BOTH a visible stale indicator (`数据已陈旧`) and independent retry (without rendering「上次收到」), retry requests only that resource, recovery clears both stale and error, and other panels continue to work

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
