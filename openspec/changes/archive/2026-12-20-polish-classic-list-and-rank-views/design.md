# Design

## Context

See [proposal.md](./proposal.md) for motivation and the 9 owner-requested enhancements.

Relevant current-state facts verified directly in the repository (`HEAD 83cc3eb3`):
- **Shared static caches (Item 45)**: `ProblemStaticDetail`, `ContestInfoStatic`, `ContestProblemListStatic`, and `ContestRank` all run through `CacheClient::get_or_load_versioned` (in-process singleflight + Redis `v2` distributed lock + PostgreSQL `cache_epoch`). `CacheEnvelope::decode` treats deserialization mismatches on upgraded structs as cache misses and transparently reloads under the lock, and already checks `envelope.valid_until_ms` on both publish (`locked.rs:396-417`) and cache hit (`locked.rs:43-48`).
- **Database schema**: `problem_statistics.ce_count` and `contest.updated_at` (with trigger `trg_contest_updated_at`) already exist in `db/migrations/0001_init.sql` and are actively maintained by judge consumers, rejudge recalculation, and contest writes. However, `submission` lacks a composite `(user_id, problem_id, id DESC)` index for per-page latest-attempt queries.
- **Disabled historical languages**: `db/legacy-migration/migrate_mysql_to_pg.py` inserts unseen legacy languages into `language` with `is_enabled = FALSE` (e.g., `id = 48`). `GET /api/languages` intentionally returns only `is_enabled = TRUE` languages.
- **ICPC post-AC rule**: `rhenium-contest/src/rank/scoreboard.rs` already skips all submissions by a user on a problem once `cell.is_solved == true`, adding zero penalty and never changing rank or First Blood.
- **Contest rank invalidation**: Currently `ContestRank` has a 15s TTL and `rhenium-submission/src/consumer/handler.rs` calls `bump_statistics_epochs` on every terminal judge result (matching `openspec/specs/judge-result-and-rejudge/spec.md`), bumping `contest_rank` epoch immediately. Under high submission rates at contest start, this triggers recomputation per judged batch rather than coalescing within a 5s window.
- **PrimeVue ProgressBar behavior**: PrimeVue 4's `ProgressBar.vue` omits the inner `.p-progressbar-label` when `value === 0`, and narrow filled bars (e.g. `1/80 = 1.25%`) cannot legibly fit percentage text inside the colored fill bar alone.

## Goals / Non-Goals

**Goals:**
- Deliver all 9 additive API fields and Classic UI updates with zero breaking changes to existing API fields (`is_solved`, `progress`, `username`, `language_id`, `user_id` remain intact).
- Guarantee `ContestRank` computes at most once per 5-second cache validity window under ordinary submission bursts (when `v2_read_enabled = true`, Redis/PG are healthy, for the same contest and epoch tuple, and no scoreboard-affecting mutation occurs) while keeping response `cache_expires_at`, cache-hit validity, and Redis publish TTL synchronized to the exact same absolute deadline.
- Keep all requester-specific attempt statuses (`user_status`) strictly outside shared static caches, evaluated from a single SQL snapshot together with `is_solved`/`accepted` using bounded `LIMIT 1` lateral lookups.
- Keep all modified/new source files cohesive (`<= 500` lines, inline `#[cfg(test)] <= 150` lines) and contracts synchronized via `make sync-contracts`.

**Non-Goals:**
- Exposing disabled historical languages in `GET /api/languages` or allowing new submissions with them.
- Supporting mixed-version API/consumer pools as a steady state for 5-second window guarantees (rollout requires draining old API/consumer instances first; see Migration Plan).
- Implementing incremental/delta scoreboard storage in Redis.
- Altering non-classic frontend themes or Playwright E2E specs outside unit/integration coverage.

## Decisions

### 1. Canonical `ProblemUserStatus` Enum in `rhenium-core`
- **Decision**: Define `ProblemUserStatus` (`Ac | Wa | Tle | Mle | Re | Ce`, serialized uppercase as `"AC" | "WA" | "TLE" | "MLE" | "RE" | "CE"`) in `rhenium-core` with `utoipa::ToSchema`, registered once in `rhenium-api/src/openapi.rs`, plus two pure conversion methods:
  - `from_problem_submission(status: JudgeStatus) -> Self`: maps `Accepted -> Ac`, `WrongAnswer -> Wa`, `TimeLimitExceeded -> Tle`, `MemoryLimitExceeded -> Mle`, `RuntimeError -> Re`, `CompileError -> Ce`, and all other statuses (`Cancelled`, `PresentationError`, `SystemError`, `Pending`, `Compiling`, `Judging`, `SubmittedFailed`) -> `Re`.
  - `from_contest_submission(status: JudgeStatus) -> Option<Self>`: maps only the 6 canonical verdicts (`Accepted -> Some(Ac)`, `WrongAnswer -> Some(Wa)`, `TimeLimitExceeded -> Some(Tle)`, `MemoryLimitExceeded -> Some(Mle)`, `RuntimeError -> Some(Re)`, `CompileError -> Some(Ce)`) and returns `None` for any other status (treated as unattempted per owner Q1).
- **Rationale**: Single source of truth across `rhenium-problem`, `rhenium-contest`, OpenAPI, and generated TypeScript types; cleanly isolates the exact mapping divergence between #1 (`RE` fallback) and #8 (non-6 -> `None`).

### 2. Single-Snapshot `LATERAL LIMIT 1` Attempt Overlay & Index Migration `0007`
- **Decision**:
  - Add `db/migrations/0007_submission_user_problem_idx.sql` with `CREATE INDEX IF NOT EXISTS idx_submission_user_problem_id ON submission (user_id, problem_id, id DESC);` and register it in `live_e2e.rs`, `cache_block1/support.rs`, and `cache_block3/support.rs`. (Note: because `status` is not an index key column, PostgreSQL performs a 1-row index seek plus heap fetch per unsolved problem—not an index-only scan.)
  - In `rhenium-problem/src/problem/catalog.rs`, both `GET /api/problems` and `GET /api/admin/problems` join the caller's single latest submission inside the **same SQL statement** as `user_solved_problem` (single MVCC snapshot, zero cross-query race):
    ```sql
    LEFT JOIN LATERAL (
      SELECT sub.status
      FROM submission sub
      WHERE $7::bigint IS NOT NULL
        AND sub.user_id = $7
        AND sub.problem_id = p.id
      ORDER BY sub.id DESC
      LIMIT 1
    ) latest ON NOT COALESCE(usp.is_solved, FALSE)
    ```
    Across all submissions (practice + contest, matching `user_solved_problem` scope per owner Q1), Rust computes `user_status`: `Some(Ac)` if `is_solved`, else `latest_status.map(from_problem_submission)` (mapping strictly after selecting the single latest row), else `None`.
  - In `rhenium-contest/src/problem/service.rs`, keep `ContestProblemListStatic` strictly requester-free. Compute per-problem aggregate counts (`submission_count`, `ac_count`, `accepted`, `attempted`) and each unsolved problem's single latest in-window submission (`ORDER BY id DESC LIMIT 1`) within the **same SQL statement / snapshot** (using `unnest($5::bigint[])` with `LEFT JOIN LATERAL` or CTE over `contest_id = $1 AND created_at BETWEEN $2 AND $3`). Rust first checks `accepted` (`Some(Ac)`), else takes the single latest in-window status and applies `from_contest_submission` (so an earlier `WA` followed by latest `Pending` returns `None`, whereas an earlier `AC` followed by `WA` or `Pending` returns `Some(Ac)`).
- **Rationale**: Eliminates split-snapshot races between AC flags and latest-status queries, avoids scanning all user submissions per problem as `DISTINCT ON` can under high submission counts, and bounds work to at most 1 lookup per unsolved problem on the current page.

### 3. Submission `nickname` and Lossless `language_name`
- **Decision**: Extend `SubmissionListItemDto` (flattened into `SubmissionDetailDto`) with `nickname: String` (`COALESCE(u.nickname, '')`) and `language_name: String` (`COALESCE(l.name, s.language_id::text)` via `LEFT JOIN language l ON l.id = s.language_id` without filtering `l.is_enabled`).
- **Rationale**: Preserves raw `nickname` on the wire (Classic `StatusIndex.vue` falls back `nickname || username` so the cell is never blank) and resolves migrated disabled languages (such as `id = 48`) directly from the `language` table without exposing disabled languages in `GET /api/languages`.

### 4. Strict 5-Second Coalescing Window & Unified Absolute Expiry Deadline for `ContestRank`
- **Decision**:
  - Change `RedisKey::ContestRank` default TTL in `rhenium-infra/src/cache/keys.rs` (and its unit test) from `15s` to `5s` (`Duration::from_secs(5)`), and change `rhenium-contest/src/rank/service.rs` TTL from `15_000` ms to `5_000` ms (`CONTEST_RANK_TTL_MS`).
  - **Single authoritative absolute deadline**: Add a window-aware versioned loader entrypoint on `CacheClient` (e.g., `get_or_load_versioned_windowed`) that sets `published_at_ms = now_ms()` and `valid_until_ms = Some(published_at_ms + ttl_ms)` right after the DB snapshot commits and returns `(T, Option<CacheWindow { published_at_ms, valid_until_ms }>)` directly from `CacheEnvelope`:
    - **Publish path (`locked.rs`)**: Computes `remaining = valid_until_ms.saturating_sub(now_ms())` immediately before Redis `SET ... PX remaining`. If `remaining > 0`, Redis stores the payload for at most `remaining` ms (never granting a fresh 5000ms window after publish delay). If `remaining <= 0` for a non-`requires_valid_until` window cache (such as `ContestRank`), the leader releases its lock **without publishing** the expired payload to Redis and returns the loaded value so no stale entry enters Redis (while `requires_valid_until = true` authorization caches keep fail-closed `BoundaryElapsed` semantics untouched).
    - **Hit path (`CacheEnvelope::decode`)**: Already enforces `now_ms() >= valid_until_ms => miss`, guaranteeing that once `valid_until_ms` passes, the very first request never hits the old snapshot even if Redis lazy expiration lags by milliseconds.
    - **HTTP response (`ContestRankDto`)**: When `v2_read_enabled == true` and `window = Some(w)`, returns `cached_at = w.published_at_ms` and `cache_expires_at = w.valid_until_ms` (if already elapsed on an unpublished slow load, `cache_expires_at <= server_time` so client countdown is immediately `0`). When `v2_read_enabled == false` (bypass), returns `cached_at = server_time` and `cache_expires_at = server_time` (immediately refreshable).
  - **Guarantee boundary & snapshot age distinction**: The "at most 1 scoreboard load per 5s window" guarantee applies when `v2_read_enabled = true`, Redis and PostgreSQL are healthy, for the same `contest_id` and authoritative epoch tuple, and while no scoreboard-affecting invalidation occurs. Distinguish the **5s cache validity window** (`published_at_ms..valid_until_ms`) from **end-to-end snapshot age**: if `load_rank` takes `D` ms to execute its `REPEATABLE READ` query, end-to-end data age can reach `D + 5s`.
  - **Narrowed active invalidation**:
    - `rhenium-submission/src/consumer/handler.rs` (ordinary terminal `judge.result` completion): stops bumping `contest_rank` epoch and stops invalidating `RedisKey::ContestRank` (continues atomic `user_profile` epoch bump and `UserStats`/`UserProfile` invalidation). Synced explicitly in `specs/judge-result-and-rejudge/spec.md` and `specs/distributed-cache-and-authz/spec.md`.
    - Active `contest_rank` / `sysadmin_members` epoch bumps remain in place ONLY for explicit admin rejudge (`rhenium-submission/src/rejudge/service.rs`) and existing scoreboard-affecting mutations: contest configuration/lineup edits (`rhenium-contest/src/contest/service.rs`), contest participant edits (`rhenium-contest/src/contest/participants.rs`), bound-problem title edits (`rhenium-problem/src/problem/service.rs:322`), and `sysadmin` membership updates (`rhenium-user/src/rbac/service.rs`). Unrelated problem edits (e.g., limits/statement/tags) never disturb the 5s window.
  - **Scoreboard identity fields**: Batch-load `username` (`u.username`) and `nickname` (`COALESCE(u.nickname, '')`) inside `load_rank` via `SELECT id, username, nickname FROM user_account WHERE id = ANY($1)` and include them on `RankRowDto` inside `CachedRank`.
  - **Frontend countdown resilience**: Classic `RankingComponent.vue` parses `cache_expires_at` and `server_time`; if either is missing or `NaN`, it falls back safely to `remainingSeconds = 0` (`"可获取最新数据"`, button enabled—never `NaN` or permanently disabled). Otherwise it computes `deltaMs = Math.max(0, expiresMs - serverMs)` and anchors to `localExpiresAt = Date.now() + deltaMs`, ticking every 1s with `"数据更新倒计时: N秒"` and clearing timers on unmount or `contestId` change.

### 5. Problem `ce_count`, Contest `updated_at`, and Shared Classic UI Helpers
- **Decision**:
  - Add `ce_count: i32` to `ProblemProgress`, `ProblemListRow`, `ProblemListItemDto`, and `ProblemDetailDto` reading existing `problem_statistics.ce_count`.
  - Add `updated_at: UtcDateTime` to `ContestListItemDto` (automatically exposed in `ContestOverviewDto` and `AdminContestDetailDto`), `ContestInfoRow`, and `LIST_QUERY` in `rhenium-contest/src/contest/{dto.rs, views.rs, catalog.rs}` reading existing `contest.updated_at`.
  - Extract a shared Classic helper (`frontend/src/themes/classic/shared/attemptStatus.ts`) mapping `ProblemUserStatus` to PrimeVue `Tag` severity/class/label (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow) reused by `ProblemsPage.vue` and `ProblemsComponent.vue`.
  - **ProgressBar zero-width & narrow-bar rendering (`ProblemsPage.vue`)**:
    - Format all 6 verdict percentages uniformly to **2 decimal places** (`0.00%`, `1.25%`, `100.00%`), returning `0.00%` (fill `0%`) when `submission_count === 0` (never `NaN`).
    - Keep the colored fill bar's percentage width strictly faithful to the real ratio (no artificial min-width distortion).
    - Because PrimeVue 4's `ProgressBar` omits `.p-progressbar-label` when `value === 0` and cannot fit text inside very narrow fills (`pct < 20`), render normal-width fills (`pct >= 20`) centered inside the filled bar via `:show-value="true"` with `0.00%`-formatted slot text, and for zero/narrow bars (`pct < 20`) disable the cramped inner label (`:show-value="false"`) while rendering an independent centered track overlay text layer (`pointer-events: none`) with high-contrast text on the track. Thus `0/0` (`0.00%`), `0/10` (`0.00%`), `1/80` (`1.25%`), and `100.00%` are all readable without altering bar proportions.

## Risks / Trade-offs

- **[Risk] Up to 5-second scoreboard staleness after ordinary submission completion (plus loader duration `D` for slow DB snapshots)** → Owner-approved (Q2 option 1) to coalesce 200-user bursts to at most 1 load per 5s window; frontend explicitly surfaces countdown and refresh readiness.
- **[Risk] Mixed-version API/consumer pools during deployment breaking 5s window or omitting new DTO fields** → Mitigated by strict drain-before-frontend rollout ordering (see Migration Plan) and defensive frontend fallbacks (`remainingSeconds = 0` when timestamps are absent).
- **[Risk] Up to 5-second nickname staleness on cached scoreboard after a profile update** → Bounded by the 5-second TTL; acceptable without coupling `user_profile` writes to global contest rank invalidation.
- **[Risk] Existing Redis `v2` payloads for `CachedRank` / `ContestInfoRow` lacking new fields during upgrade** → `CacheEnvelope::decode` treats deserialization failure as a clean cache miss and rebuilds under lock (explicitly verified in Block 1 tests).

## Migration Plan

1. **Database migration (online-safe)**: Apply `db/migrations/0007_submission_user_problem_idx.sql` via `make db-init` (idempotent `CREATE INDEX IF NOT EXISTS`; zero table rewrites).
2. **Backend rollout & old-pool drain**: Deploy new `rhenium-api` (including the updated `judge.result` consumer) and **drain all old API/consumer instances to zero** before enabling the new frontend or running 5s-window acceptance. (Pre-warmed old `CachedRank` and `ContestInfoRow` Redis payloads fail `serde_json::from_value` in `CacheEnvelope::decode` and cleanly rebuild on first read without errors.)
3. **Frontend rollout**: Deploy updated Classic frontend assets once the backend pool is 100% upgraded.
4. **Rollback strategy**:
   - First restore the previous compatible frontend build (so clients do not expect new fields).
   - Then roll back `rhenium-api` / consumer nodes. Existing `v2` entries written by new nodes either ignore extra JSON fields on old serde structs or expire naturally within 5s (`ContestRank`) / `contest_meta` epoch (`ContestInfoStatic`), and `cache.v2_read_enabled = false` remains available as an immediate bypass.
   - Index rollback (if ever needed): `DROP INDEX IF EXISTS idx_submission_user_problem_id;`.
5. **Pre-existing worktree edit**: Keep `Makefile:74` (`dev-api --bin rhenium-api`) untouched during Block 1 and Block 2 and include it in the final owner-approved commit.
