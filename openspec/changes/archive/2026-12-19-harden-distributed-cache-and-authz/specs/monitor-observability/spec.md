## MODIFIED Requirements

### Requirement: Monitor overview endpoint aggregates timezone-aware dashboard metrics, verdicts, trends, and active contests
`GET /api/admin/monitor/overview` MUST require `monitor:view`, validate `tz_offset_mins` (`-720..=840`, default `0`), bound combined age `<= 5s` (`<= 2s` local over `<= 3s` locked `(tz,day)` cache, both midnight-clamped; probes local), returning `summary` (users, online sessions, problems, contests, today/total submissions, `stuck_count`, judger/queue counts, unresolved errors), `today_verdicts` (all 13 `JudgeStatus`), `today_languages`, 24 zero-filled `hourly_trend`, and `active_contests`.

#### Scenario: Overview respects timezone offset and zero-fills 24 hourly buckets
- **WHEN** an admin calls `GET /api/admin/monitor/overview?tz_offset_mins=480`
- **THEN** today's submission, accepted, verdict, and language totals align to UTC+8 midnight via the shared locked aggregate without crossing midnight into stale previous-day data
- **AND** `hourly_trend` returns exactly 24 ordered hourly buckets with zero counts for hours without submissions

#### Scenario: Out-of-range timezone offset is rejected
- **WHEN** an admin calls `GET /api/admin/monitor/overview?tz_offset_mins=900`
- **THEN** the endpoint returns HTTP 400 with `ErrorCode::ValidationFailed`
