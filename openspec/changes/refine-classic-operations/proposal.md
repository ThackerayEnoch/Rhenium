## Why

Classic operators need usable contest exports, a feedback list that prioritizes active items, and a dashboard that surfaces actionable service and queue information. Several requested display values also need explicit API support.

## What Changes

- Propose staff-only contest scoreboard downloads for all rows, rows with at least one solve, and rows without a solve.
- Propose an active feedback filter that excludes closed issues from the server result and total. Retain explicit all-status and closed views.
- Propose a shorter read-only dashboard that prioritizes service health, judging, and errors and can open the existing stuck-submission list.
- Request review of the missing practice CE count, practice attempted status, and contest last-update timestamp before adding them. Keep submission usernames until a nickname source is approved.

## Capabilities

### New Capabilities

- `classic-contest-rank-download` for staff downloads of the visible official scoreboard.
- `classic-monitor-dashboard` for operator-facing health and judging diagnostics.

### Modified Capabilities

- `issue-tracker` gains optional exclusion of closed feedback in list requests.

## Impact

Touches classic contest, feedback and monitoring views and their feature logic. The proposed feedback filter requires an API change. Judge execution, roster access, monitoring privileges, moderation and database migrations are outside this proposal. The three missing display values remain review items with separate contract decisions.
