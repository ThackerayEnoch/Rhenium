# distributed-cache-and-authz Specification

## Purpose

Define Rhenium's multi-instance distributed cache locking engine, PostgreSQL-backed authoritative cache epochs and crash-safe session revocation outbox, 15-minute hard-capped endpoint authorization decision caching, shared static data cache isolation across all 17 registered families, and controlled pool drain cutover and safe bypass rollback guarantees.

## Requirements

### Requirement: Authoritative cache epochs and session revocations commit atomically with domain writes
Sensitive caches MUST key off monotonic PG `cache_epoch` bumped inside the owning tx. Session-revoking writes MUST bump per-user `user_session` and enqueue `session_revocation_outbox` atomically; auth middleware MUST check `user_session` before sliding renewal (`401 AuthTokenExpired`), conditional cleanup MUST not evict newer logins, and monotonic guarded login issuance MUST reject lower-epoch late logins without replacing active sessions.

#### Scenario: Writer crashes mid-revocation after PostgreSQL commit
- **WHEN** an administrator updates role permissions or user roles, PostgreSQL commits the new `user_session` epochs and outbox rows, and the API process exits before finishing Redis cleanup
- **THEN** another API instance immediately rejects the affected user's old token on auth-only routes with HTTP 401 `ErrorCode::AuthTokenExpired` without renewing it, unrelated users remain online, and a later outbox retry does not evict a newer login

#### Scenario: Pre-revocation login completing late cannot replace a newer session or leave stale state
- **WHEN** login A reads `user_session = 0`, an RBAC revocation commits `user_session = 1` and cleans Redis, login B succeeds at epoch `1` (or no login B occurs), and login A then attempts final issuance
- **THEN** login B (its token, reverse mapping, and online index) remains intact, login A does not return HTTP 200 with a dead session, and no stale epoch-0 online record is left in Redis (while same-epoch normal re-login still replaces the previous token)

#### Scenario: Redis restart wipes cached keys without reviving stale epochs
- **WHEN** Redis is flushed after an entity's `cache_epoch` exceeds `1` and a valid test session is re-issued
- **THEN** subsequent reads resolve the persisted epoch from PostgreSQL and never revive keys from earlier generations

### Requirement: All rebuildable shared caches enforce atomic lease-verified distributed locking
All 17 registered rebuildable shared cache families MUST route through `CacheClient::get_or_load_locked` using hash-tagged `v2` data and lock keys, in-process singleflight without persistent L1 storage, coupled bounded leases (`renew * 2 < lease`), and a single atomic Lua script verifying lease ownership before writing and releasing the lock. Lost-lease leaders MUST NOT publish, `4xx` errors MUST be preserved, `5xx` MUST NOT be cached, and lock wait timeout MUST return HTTP 503.

#### Scenario: Two API instances coalesce 200 concurrent requests for one cold key
- **WHEN** 200 concurrent requests across two independent `rhenium-api` processes request the same cold cached key under a healthy lease with no active mutation
- **THEN** only one process executes the business database loader while all remaining callers receive the cached result without executing the business loader against PostgreSQL (authoritative epoch queries are counted separately)

#### Scenario: Expired leader lease cannot overwrite a newer published cache value
- **WHEN** leader A pauses past `lock_lease_ms`, leader B acquires the lease and publishes a newer result, and leader A resumes to publish its older result
- **THEN** the atomic Lua publish script rejects leader A's write without deleting leader B's lock or overwriting leader B's cached value

#### Scenario: Follower lock wait budget exhaustion fails closed with HTTP 503
- **WHEN** a leader stalls beyond `lock_wait_budget_ms` while holding the lock
- **THEN** waiting followers do not stampede PostgreSQL and return HTTP 503 `ErrorCode::ServiceUnavailable`

### Requirement: Endpoint authorization decisions are cached up to a hard 900-second ceiling
Endpoint authorization outcomes (`Allow` with projection flags or `Deny` with existing `ErrorCode`) across RBAC, composite, issue, problem, contest, split clarification, and submission policies (preserving closed-issue manager, `submission:view:all`, and hidden-practice author exceptions) MUST be cached via `AuthzContext` up to a non-sliding 900s ceiling clamped by strictly future `valid_until` boundaries checked at publish and hit time. Sensitive writes MUST re-verify in transaction.

#### Scenario: Same user and resource cache distinct decisions across operations without leaking errors
- **WHEN** an enrolled participant creates and lists clarifications after contest end (in either order), views their own hidden practice submission, or an `issue:manage` caller updates or comments on a closed issue
- **THEN** each operation evaluates under its distinct policy preserving exact `200`/`400`/`403`/`404` status codes, error codes, side effects, and projections matching the uncached baseline

#### Scenario: Publish-time and hit-time valid_until checks prevent crossing time boundaries
- **WHEN** an authorization decision is evaluated 5 seconds before a future `contest.start_time`, `end_time`, or `expire_at`, or approaches 900 seconds
- **THEN** crossing the boundary during load aborts cache publication and any request at or after `valid_until` recomputes immediately without reusing the stale decision

### Requirement: Shared static caches isolate requester-specific fields and define explicit exclusions
Cross-requester shared static caches MUST exclude requester-specific fields (`is_solved`, `progress`, `is_registered`, staff flags, unredacted protected views) while permitting subject-owned public stats (`UserRankPage`, `ContestRank`, `UserProfile`). Judge/testcase metadata caches MUST bind to authoritative `problem.judge_version`, testcase bytes MUST never enter Redis, `NotFound` caches cover only subject-independent 404s, and exclusions MUST be explicit.

#### Scenario: Two users receive distinct personal projections from one shared static cache entry
- **WHEN** user A (who solved problem P) and user B (who has not) request `GET /api/problems/{P}`
- **THEN** both share the cached `ProblemStaticDetail` while receiving `is_solved = true` for user A and `is_solved = false` for user B

#### Scenario: Runtime atomic keys and node-local probes remain outside rebuildable cache locks
- **WHEN** the cache registry is audited against `RedisKey`
- **THEN** runtime atomic state (`LoginToken`, `LoginUser`, `OnlineTokenIndex`, rate limits, `JudgePendingQueue`, `SubmissionStatus` CAS) and node-local monitor probes remain outside rebuildable cache locking while all 17 registered rebuildable families enforce it

### Requirement: Multi-instance rollout enforces drain cutover barrier and safe bypass rollback
`v2` cache keys MUST use an isolated namespace and versioned envelope (`schema_ver`). Cutover MUST drain all pre-`0006` nodes and in-flight legacy login/revocation requests to zero (aborting on timeout, with no fixed-0 signing mode) before routing traffic to the new pool and allowing the first `user_session` increment. Setting `cache.v2_read_enabled = false` MUST bypass only rebuildable caches to PG without skipping session-epoch checks or reading stale legacy keys.

#### Scenario: Controlled drain cutover and bypass rollback preserve session and content consistency
- **WHEN** an in-flight legacy login is paused during cutover, the drain barrier blocks shifting traffic until it completes (or aborts on timeout), then traffic shifts 100% to the new pool, a revoked user re-logs in across nodes, a legacy-warm notice is hidden under `v2` with interrupted cleanup, and `v2_read_enabled` flips to `false`
- **THEN** no legacy login races the first epoch increment, the re-logged-in user succeeds across all instances, unrelated users remain online, and reads bypass stale legacy keys to PG continuing to return HTTP 404 `NoticeNotFound`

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
