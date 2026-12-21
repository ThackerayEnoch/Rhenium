# Submission lifecycle delta

## ADDED Requirements

### Requirement: The submission policy gates new practice and contest submissions

`POST /api/submissions` MUST enforce the global submission policy before consuming a rate-limit allowance, storing submissions, updating progress or pending indexes, or publishing judge tasks. Existing reads, queue processing and authorized administrative rejudge continue under existing rules.

#### Scenario: A submission is rejected during closure while an admitted task completes
- **WHEN** an otherwise entitled user sends a valid practice or contest submission while new submissions are closed and another accepted task is in flight
- **THEN** the new request returns 403 `FeatureDisabled` without business side effects
- **AND** the earlier submission can advance to a terminal result and be read according to existing access rules
