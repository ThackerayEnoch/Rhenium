# distributed-cache-and-authz Spec Delta

## ADDED Requirements

### Requirement: Contest scoreboard applies a 5-second coalescing window for ordinary judge completions
`ContestRank` MUST stay in the 17 locked rebuildable families with a 5-second TTL and one `valid_until_ms` deadline for hit checks and publish TTL (never publishing expired values). Ordinary terminal judge completions MUST bump `user_profile` without bumping `contest_rank`, while admin rejudge, contest config/lineup/participant edits, bound-problem title edits, and `sysadmin` membership updates MUST bump epochs atomically.

#### Scenario: Ordinary terminal judge completion preserves warm ContestRank cache epoch while bumping user_profile
- **WHEN** a contest submission finishes judging through the normal judge-result consumer
- **THEN** PostgreSQL increments the user's `user_profile` epoch atomically without incrementing `contest_rank` epoch, keeping any active 5-second scoreboard snapshot valid until `valid_until_ms`

#### Scenario: Explicit admin rejudge invalidates ContestRank atomically in-transaction
- **WHEN** an administrator triggers `/api/admin/rejudge` affecting a contest submission
- **THEN** PostgreSQL increments both `user_profile` and `contest_rank` epochs in the same transaction (rolling back the entire rejudge if `contest_rank` epoch update fails)

#### Scenario: Delayed publish past valid_until_ms does not publish an expired scoreboard snapshot
- **WHEN** a `ContestRank` loader is artificially delayed so `now_ms() >= valid_until_ms` before Redis publish
- **THEN** the leader releases its distributed lock without writing the expired payload to Redis so subsequent callers recompute immediately
