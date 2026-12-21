# Monitor observability delta

## MODIFIED Requirements

### Requirement: Monitor overview endpoint aggregates timezone-aware dashboard metrics, verdicts, trends, and active contests

`GET /api/admin/monitor/overview` MUST require `monitor:view`, validate `tz_offset_mins` (`-720..=840`, default `0`), and bound shared and local overview cache age to 5 seconds (at most 3 and 2 seconds respectively, both clamped to midnight). It MUST return summary counts, all 13 local-day verdicts, local-day languages, 24 rolling hourly buckets and active contests. Judger probes run independently of the aggregate cache.

#### Scenario: Overview respects timezone offset and zero-fills 24 hourly buckets
- **WHEN** an admin calls `GET /api/admin/monitor/overview?tz_offset_mins=480`
- **THEN** today's submission, accepted, verdict, and language totals align to UTC+8 midnight via the shared locked aggregate without crossing midnight into stale previous-day data
- **AND** `hourly_trend` returns the current hour and previous 23 hours as ordered timestamped buckets, with zeros for hours without submissions, even when the series crosses local midnight

#### Scenario: Out-of-range timezone offset is rejected
- **WHEN** an admin calls `GET /api/admin/monitor/overview?tz_offset_mins=900`
- **THEN** the endpoint returns HTTP 400 with `ErrorCode::ValidationFailed`

#### Scenario: Queue sampling is unavailable
- **WHEN** other overview sources succeed and task-queue sampling fails
- **THEN** the response reports a null pending queue length and preserves the other available values
