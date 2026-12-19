# Change Proposal: Distributed Cache, Universal Distributed Locking, and 15-Minute Endpoint Authorization Caching

- **Change ID**: `harden-distributed-cache-and-authz`
- **Level**: Level 3 (High Impact — multi-instance caching architecture, PostgreSQL epoch & revocation outbox migration, authentication/authorization hot path, shared static caches)
- **Tracking Item**: Orca Item 45
- **Baseline**: `master` @ `4375815a00dfd016f35e51af4b846195cd507c31` (includes global login wall and enriched list DTOs)
- **Plan Review Status**: Round 5 revision closing `CACHE45-独审-06` (P1) and `CACHE45-独审-03` (P2 text cleanup); `01`, `02`, `04`, `05`, `07`, `08` already closed

## Problem Statement

Rhenium is a distributed Online Judge designed for multi-instance `rhenium-api` deployment, yet its current caching layer has four structural gaps:

1. **Zero business use of distributed locks**: `rhenium-infra/src/cache/lock.rs` is unused by any handler. Five of the seven existing shared caches (`SystemConfigPublic`, `NoticeList`, `NoticeInfo`, `UserProfile`, `UserRankPage`) use bare `get_json`/`set_json` without coalescing or locking. The remaining two (`AllLanguages`, `ContestRank`) use process-local `moka` coalescing only, letting every API instance stampede PostgreSQL on expiry and collapsing `4xx` business errors into `500 InternalError`.
2. **No endpoint authorization decision caching and crash-gap session revocation**: Every resource/contest/issue/submission authorization check hits PostgreSQL directly, while RBAC/user-status mutations revoke Redis sessions post-commit without a PostgreSQL-authoritative revocation epoch (leaving old sessions valid on auth-only endpoints if the writer crashes mid-revocation).
3. **Weak post-commit invalidation**: Existing caches rely solely on best-effort post-commit Redis `DEL`, which cannot prevent stale backfill or survive writer crashes between `COMMIT` and Redis cleanup.
4. **Incomplete static-data coverage**: High-read shared static data (`problem` static detail, unfiltered enabled `tag` list, `problem` judge/testcase metadata, `contest` overview/announcements/lineup/problem detail, shared monitor overview aggregation) bypasses Redis or duplicates DB aggregation across instances.

## Proposed Solution (Contract-Preserving Default Baseline)

Execute one unified Level 3 architecture in **three independently verifiable vertical blocks**:

1. **Block 1 — Authoritative Epoch & Revocation Outbox, Atomic Lock Engine & Existing 7 Shared Caches**:
   - Add `db/migrations/0006_cache_version_epochs.sql` creating `cache_epoch` (monotonic domain & per-user `user_session` epochs) and `session_revocation_outbox` (durable conditional cleanup queue) updated atomically inside owning write transactions (`CACHE45-独审-01`).
   - Bind sessions at login to `user_session` epoch inside an internal Redis storage wrapper (zero public `AuthSession` DTO change) using a short per-user PG lock + monotonic epoch-guarded Redis Lua issuance + post-issue epoch guard (`CACHE45-独审-08`); enforce epoch verification in `require_auth_middleware` BEFORE sliding renewal and handler execution; use conditional Lua cleanup so late retries never evict newer logins; cut over traffic through a controlled pool drain barrier before allowing the first epoch increment (`CACHE45-独审-06`).
   - Implement `CacheClient::get_or_load_locked` with `v2` hash-tagged keys (`rhenium:cache:v2:{<tag>}:d` and `:l`), in-process singleflight (no persistent L1), bounded cross-instance lease with coupled renewal/deadline validation, **single atomic Lua lease-verified publish & conditional release**, `Found | NotFound` envelope preserving `4xx` errors, never caching `5xx`, `503` on follower wait timeout, and bypass-read rollback mode (`v2_read_enabled = false` reads DB directly, never stale legacy keys) (`CACHE45-独审-02`, `06`).
   - Migrate all 7 existing shared caches (`SystemConfigPublic`, `NoticeList`, `NoticeInfo`, `UserProfile`, `UserRankPage`, `AllLanguages`, `ContestRank`) to `get_or_load_locked` with epoch protection and explicit post-commit cleanup.
2. **Block 2 — 15-Minute Hard-Capped Endpoint Authorization Decision Cache**:
   - Cache actual endpoint authorization outcomes (`Allow(Projection)` / `Deny(ErrorCode)`) across entry RBAC/composite policies and resource policies (issues, problems, contests, clarifications, submissions) via a unified `AuthzContext`, strictly preserving existing `ErrorCode`s (`CACHE45-独审-03`).
   - Enforce a hard **900-second non-sliding upper bound** clamped by `valid_until_ms = min(now + 900s, expire_at, start_time, end_time)` with both publish-time and hit-time `valid_until` verification and snapshot-epoch mismatch retry.
3. **Block 3 — Full Shared Static Cache Coverage & End-to-End Multi-Instance Acceptance**:
   - Add locked, epoch-protected caches for `AllEnabledTags`, `ProblemStaticDetail`, `ProblemJudgeInfo` / `ProblemTestcaseInfo` (strictly bound to authoritative `problem.judge_version`, never testcase bytes), `ContestInfoStatic`, `ContestAnnouncements`, `ContestProblemListStatic`, `ContestProblemDetailStatic`, and `MonitorOverviewShared` (combined age `<= 5s`: `<= 2s` in-process outer cache over `<= 3s` shared locked aggregate, both clamped to local midnight, keeping node-local probes local) (`CACHE45-独审-05`, `07`).
   - Verify each block independently and run the full >=2-process `rhenium-api` acceptance & fault-injection suite in Block 3 (`CACHE45-独审-06`).

## Preserved Existing Contracts (`CACHE45-独审-04`, `07`)

By default, this proposal **does NOT alter** any ratified behavioral or DTO contract:
- **Immediate session revocation preserved**: RBAC/ban/expire/password mutations continue immediately revoking active Redis sessions (`auth-session:18`, `rbac-authorization:62-67`), now hardened with in-tx `user_session` epoch enforcement and durable conditional retry.
- **Contest rank TTL & invalidation preserved**: `ContestRank` retains its `15s` fixed TTL and both terminal-verdict and rejudge invalidation (`contest-rank-and-clarifications:10`, `judge-result-and-rejudge:15,30`), plus `contest_rank` / `sysadmin_members` epoch protection.
- **All public OpenAPI/TS DTO contracts preserved**: `AuthSession`, `RankRowDto`, and `ContestProblemDto` schemas remain unchanged. **Explicit `B5-独审-03` boundary**: baseline `ContestProblemDto` (list) does not currently expose per-problem `languages` (only `ContestProblemDetailDto` does); `ContestProblemListStatic` caches the current list fields (keeping internal language intersection ready), and **`B5-独审-03` is explicitly NOT closed by this change** (must be addressed separately when/if `ContestProblemDto` schema is updated).
- **Global login wall preserved**: Authentication middleware runs before all business caches; touched domain delta specs disambiguate "public" as authenticated standard-user projections without dropping any existing requirement clauses (`CACHE45-独审-07`).

## Separated Optional Product Decisions (Owner Choice Outside Default)

These options are **explicitly decoupled** from the default baseline and will only be applied via `openspec-update-change` (with required delta specs and re-review) if Owner explicitly opts in:

- **Opt-1 (Lock Wait Timeout Policy)**:
  - **Opt-1A (Default / Recommended)**: Return `503 ServiceUnavailable` when follower wait budget (`3s`) expires.
  - **Opt-1B**: Fall back to a single bounded DB read on wait timeout.
- **Opt-2 (RBAC Mutation Session Revocation)**:
  - **Default**: Keep immediate Redis session revocation + authoritative `user_session` epoch (`auth-session:18`, `rbac-authorization:62-67`).
  - **Opt-2-NoKick**: Stop kicking online sessions on role/permission change (requires delta specs on `auth-session` and `rbac-authorization`).
- **Opt-3 (ContestRank 5s Throttle & Identity Fields)**:
  - **Default**: Keep `15s` TTL, terminal & rejudge invalidation, and existing `RankRowDto`.
  - **Opt-3a**: Change `ContestRank` to `5s` TTL and drop terminal-verdict invalidation (requires delta specs on `contest-rank-and-clarifications` and `judge-result-and-rejudge`; `5s` is cache age from write, not a hard E2E SLA).
  - **Opt-3b**: Add `username` and `nickname` to `RankRowDto` (separate OpenAPI/TS contract change).

## Explicit Scope & Exclusion Ledger (`CACHE45-独审-05`)

- **Included — All 17 Rebuildable Shared Cache Families (100% behind `get_or_load_locked`)**:
  - Existing 7: `SystemConfigPublic`, `NoticeList`, `NoticeInfo`, `UserProfile`, `UserRankPage` (`page_size=20`), `AllLanguages`, `ContestRank`.
  - Authz: `AuthzDecision` (entry RBAC/composite + resource policies).
  - New static/shared 9: `AllEnabledTags` (`keyword=None`), `ProblemStaticDetail`, `ProblemJudgeInfo`, `ProblemTestcaseInfo`, `ContestInfoStatic`, `ContestAnnouncements`, `ContestProblemListStatic`, `ContestProblemDetailStatic`, `MonitorOverviewShared` (timezone/local-day shared dashboard aggregation with combined age `<= 5s`: `<= 2s` in-process outer cache over `<= 3s` shared locked aggregate, both clamped to local midnight).
- **Excluded — Runtime Atomic State (NOT rebuildable caches; retain atomic Redis/Lua semantics)**:
  - `LoginToken`, `LoginUser`, `OnlineTokenIndex`, `LoginFailCount`, `IpLoginSpeed`, `SubmissionCooldown`, `SubmissionMinuteWindow`, `JudgePendingQueue`, `SubmissionStatus` (CAS).
- **Excluded — Node-Local Telemetry**:
  - `rhenium-monitor` `ApiMetrics`, `system_cache` (5s), `storage_cache` (30s), and per-node judger probes.
- **Excluded — Dynamic / Filtered / Personalized / Streaming Reads (Rationale: high cardinality, per-user state, or disk streaming)**:
  - Filtered/paginated `GET /api/problems`, `GET /api/contests`, `GET /api/submissions` cursor listings; `GET /api/users/rank` when `page_size != 20`; keyword-filtered `GET /api/tags?keyword=...`; `GET /api/users/me`; `GET /api/uploads/*` disk streaming; admin list/audit/statistics endpoints; testcase file bytes (local disk only, `ARCH-独审-01` preserved).

## Affected Capabilities

- **New**: `distributed-cache-and-authz`
- **Modified**: `database-migrations`, `service-configuration`, `system-configuration`, `site-notices`, `user-profile-and-ranking`, `problem-tags-and-languages`, `problem-catalog`, `contest-problems-and-collab`, `monitor-observability`

## Governance

Per `docs/standards/openspec-workflow.md` (Level 3): no code implementation starts until `GPT6.3` issues `PLAN_APPROVED`, `make openspec-check` passes strictly, and Owner explicitly approves the final plan and optional decisions.
