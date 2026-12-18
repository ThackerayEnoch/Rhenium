# Proposal

## Why

The classic site has restored general problem and submission views. Restore the mounted legacy contest participation workflow against the Rhenium contest service.

## What Changes

- Restore the original contest menu item, hall, contest shell, and participant tabs.
- Directly migrate legacy introduction, enrollment, problem lineup, scoreboard, announcements, and clarification presentation. Reuse the legacy problem and judging views for contest-scoped work.
- Use the existing generated contracts for eligibility, membership, effective limits, submissions, ranking, and threaded clarifications.
- Preserve the legacy structures at approved exceptions and verify both running frontends under equivalent data and roles.

## Capabilities

### New Capabilities

- `classic-contest-participation` covers contest discovery, entry, problem solving, and participant communication in classic.

### Modified Capabilities

None.

## Impact

Adds the V06 routes and contest feature in the frontend. Uses current server authorization and generated contracts. Contest administration, roster exports, announcement publishing, and staff clarification management are outside the batch.
