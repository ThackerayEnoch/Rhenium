## MODIFIED Requirements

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
