# Architecture Design: Distributed Cache, Universal Distributed Locking, and 15-Minute Endpoint Authorization Caching

- **Change ID**: `harden-distributed-cache-and-authz`
- **Audit Mapping**: Closes `CACHE45-独审-06` (P1) and `CACHE45-独审-03` (P2 text cleanup); `01`, `02`, `04`, `05`, `07`, `08` already verified closed in Rounds 2–4
- **Crate Boundaries**: Core cache engine, epoch/outbox DB helpers, and read-only authz projection queries live in `rhenium-infra`; `AuthzContext`, `AuthzPolicyId`, `StoredSession`, and decision evaluation traits live in `rhenium-auth`. Domain crates (`rhenium-user`, `rhenium-problem`, `rhenium-contest`, `rhenium-submission`, `rhenium-monitor`) MUST NOT introduce mutual crate dependencies.

---

## 1. Authoritative Consistency Model, PG Epoch Ledger & Crash-Safe Session Revocation (`CACHE45-独审-01`)

### 1.1 Explicit Consistency Boundary

> **Normative Guarantee**: Any request beginning **after** a PostgreSQL write transaction commits MUST NOT observe a pre-commit authorization decision, stale visibility state, or a revoked session. Any in-flight sensitive write MUST re-verify authoritative state inside its own database transaction before mutating data.

### 1.2 PostgreSQL Schema (`db/migrations/0006_cache_version_epochs.sql`)

```sql
CREATE TABLE IF NOT EXISTS cache_epoch (
    scope TEXT NOT NULL,
    entity_id BIGINT NOT NULL DEFAULT 0,
    version BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (scope, entity_id)
);

CREATE TABLE IF NOT EXISTS session_revocation_outbox (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    min_session_epoch BIGINT NOT NULL,
    attempts INT NOT NULL DEFAULT 0,
    next_retry_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_session_revocation_outbox_due
    ON session_revocation_outbox (next_retry_at ASC, id ASC);
```

- **Global singleton scopes seeded at `entity_id = 0, version = 1`**:
  - `rbac_global`, `sysadmin_members`, `config_public`, `notices_global`, `tags_global`, `languages_global`, `problem_create`, `contest_create`, `user_create`, `issue_create`.
- **Entity-scoped epochs (`entity_id = <domain_id>`)**:
  - `user_session(uid)` — per-user session revocation generation (NEVER global; avoids kicking unrelated users).
  - `user_authz(uid)` — per-user role set, `is_disabled`, `expire_at`.
  - `user_profile(uid)` — public profile, nickname, avatar, roles, own stats.
  - `notice_item(nid)`, `issue_meta(iid)`, `problem_display(pid)`.
  - `contest_meta(cid)`, `contest_rel(cid)`, `contest_announcements(cid)`, `contest_problem_proj(cid)`, `contest_rank(cid)`.
- **Atomic In-Transaction Bump Helpers** (`rhenium_infra::db`):
  - Single-entity `bump_cache_epoch(tx, scope, entity_id)` and set-based batch `bump_cache_epochs_batch(tx, scope, &[entity_id])` using `INSERT ... ON CONFLICT (scope, entity_id) DO UPDATE SET version = cache_epoch.version + 1, updated_at = NOW() RETURNING entity_id, version`.
  - Executes inside the owning business transaction so rollbacks automatically roll back epoch bumps.
- **Authoritative Version Resolution (Never Defaulting Missing Redis Keys to `0`)**:
  - Authoritative versions exist **only** in PostgreSQL `cache_epoch` (never stored as authoritative in Redis).
  - Absence of an entity row in PostgreSQL `cache_epoch` means that entity has never been bumped since `0006` (authoritative PG version `0`). Once bumped to `v >= 1`, even a complete Redis `FLUSHDB` / restart still resolves `v` from PostgreSQL, so generations `0..v-1` can NEVER be revived.
  - Sensitive reads fetch required `(scope, entity_id)` epochs in **narrow batched PK lookups** against PostgreSQL primary (1 narrow entry lookup in auth middleware plus, on resource-scoped routes, 1 narrow resource lookup combining resource epochs and routing/boundary fields; approved by Owner `e780`). Cache loaders execute inside a single `REPEATABLE READ READ ONLY` transaction reading both epochs and underlying facts from one snapshot.
  - **Honest Trade-Off**: Sensitive authentication/authorization/visibility reads execute **1 narrow PK batch query for entry-only routes, or 2 narrow PK batch queries (1 entry + 1 resource) for resource-scoped routes** against PostgreSQL primary (NOT "zero PG"), replacing multi-table joins, RBAC queries, statement loads, and scoreboard scans. If PG epoch confirmation fails, auth/authz MUST fail closed (`503`/`500`) and MUST NOT reuse cached `Allow` outcomes.
  - **Post-Commit Cleanup**: Existing explicit post-commit `cache.invalidate_many(...)` calls remain intact for immediate Redis memory reclamation; correctness never depends on them completing before a crash.

### 1.3 Crash-Safe Per-User Session Revocation Protocol (`CACHE45-独审-01`)

To prevent surviving Redis tokens from passing auth-only routes when a writer crashes after `COMMIT` and before finishing Redis revocation:

1. **Internal Redis Storage Wrapper (Zero Public DTO Change)**:
   - Public `AuthSession` (`rhenium-auth/src/lib.rs`, OpenAPI/TS) remains unchanged.
   - `SessionStore` serializes an internal wrapper `StoredSession { #[serde(flatten)] session: AuthSession, #[serde(default)] session_epoch: Option<i64> }` into `rhenium:auth:token:{token}`.
   - Legacy tokens issued before upgrade deserialize cleanly as `session_epoch: None`.
2. **Protected Monotonic Issuance at Login (`CACHE45-独审-08`)**:
   - Slow password verification (`verify_password`) runs **outside** any DB or Redis lock.
   - **Short PG Serialization Check (No Redis I/O Inside PG Lock)**: After password verification succeeds, open a short PG transaction locking `SELECT is_disabled, expire_at, password_hash FROM user_account WHERE id = $1 FOR UPDATE` — the exact same per-user row locked by `update_user_roles`, `admin::update_user`, `change_password`, and (in ascending `user_id` order) `update_role_permissions` (mutual exclusion even before any `cache_epoch(user_session, uid)` row exists!). Confirm account is still active and `password_hash` unchanged, load fresh `(roles, perms, authoritative user_session epoch E)`, and commit PG tx immediately.
   - **Monotonic Epoch-Guarded Single-Login Redis Lua (`SessionStore::issue_with_epoch`)**:
     - Maintain per-user epoch floor key `rhenium:auth:user_min_epoch:{uid}` (updated monotonically by revocation cleanup/outbox AND by issuance).
     - In one atomic Redis Lua script (`KEYS[1]=LoginToken(new)`, `KEYS[2]=LoginUser(uid)`, `KEYS[3]=OnlineTokenIndex`, `KEYS[4]=user_min_epoch(uid)`):
       1. Read `min_epoch = tonumber(redis.call('GET', KEYS[4]) or '0')` and existing token's `existing_epoch` (if any).
       2. `floor = math.max(min_epoch, existing_epoch)`.
       3. **If `incoming_epoch < floor`**: **ABORT immediately** (return `0`) — MUST NOT delete existing active token, reverse mapping, or online index, and MUST NOT write the stale login!
       4. **If `incoming_epoch >= floor`** (covers both normal same-epoch re-login replacement per `auth-session:9-15` and higher-epoch login): atomically evict previous token & its `OnlineTokenIndex` entry, store `StoredSession { session, session_epoch: Some(incoming_epoch) }`, update `LoginUser(uid)`, add to `OnlineTokenIndex`, and advance `KEYS[4]` to `incoming_epoch`. Return `1`.
   - **Post-Issue PG Epoch Guard (Covers PG-Commit-Before-Redis-Cleanup Crash Window)**:
     - Immediately after Lua returns `1`, read `user_session(uid)` from PG primary. If `pg_ver > incoming_epoch`, execute conditional Lua cleanup with `min_session_epoch = pg_ver` (removing only tokens `< pg_ver`, never touching a newer login B) and fail/re-authenticate (NEVER return HTTP 200 with a dead session and NEVER re-stamp an old authentication payload with the new epoch!).
3. **In-Transaction Epoch Bump + Outbox Enqueue (All Revoking Writers)**:
   - `PUT /api/admin/users/{id}/roles` → locks `user_account FOR UPDATE`, bumps `user_session(uid)` + `user_authz(uid)` + `user_profile(uid)`, and inserts `(uid, new_ver)` into `session_revocation_outbox` in the same tx.
   - `PUT /api/admin/roles/{id}/permissions` → locks `role FOR UPDATE` and affected `user_account` rows in deterministic ascending `id` order (`FOR UPDATE`), batch-bumps `user_session(uid)` + `user_profile(uid)` for **only those affected users**, bumps `rbac_global`, and inserts `(uid, new_ver)` rows into `session_revocation_outbox` in the same tx (unrelated users are NOT bumped and stay online).
   - `PUT /api/admin/users/{id}` (when disabled, expired, or password reset), `PUT /api/users/me/password`, and `DELETE /api/admin/online-users/{user_id}` → lock `user_account FOR UPDATE`, bump `user_session(uid)` + enqueue `session_revocation_outbox` in tx.
4. **Authentication Middleware Verification BEFORE Sliding Renewal**:
   - `require_auth_middleware` loads `StoredSession` from Redis, then checks `user_session(uid)` from PostgreSQL primary (combined into the same narrow batched authoritative lookup used by `AuthzContext` — zero extra round trip).
   - **Rule**: Accept iff `(stored.session_epoch == Some(auth_ver)) || (stored.session_epoch.is_none() && auth_ver == 0)`.
   - If rejected (stale epoch, including legacy `None` once `auth_ver >= 1`): **immediately return HTTP 401 `ErrorCode::AuthTokenExpired`**, **DO NOT renew token TTL**, and trigger conditional cleanup for that token.
5. **Conditional Lua Physical Cleanup & Durable Retry**:
   - Post-commit normal path immediately executes conditional Lua revocation against `LoginUser(uid)`, `LoginToken(tok)`, `OnlineTokenIndex`, and `user_min_epoch(uid)`: advances `user_min_epoch(uid)` to `max(current, min_session_epoch)`, and deletes the token, reverse mapping, and online-index entry **ONLY IF** the stored token's `session_epoch` is `< min_session_epoch` (or `None` when `min_session_epoch >= 1`).
   - Thus, if a user logs back in after revocation (`session_epoch == min_session_epoch`), a delayed or retried cleanup **NEVER evicts the newer login**, and a late pre-revocation login A (`epoch < min_session_epoch`) is blocked by `user_min_epoch(uid)` even when no login B exists!
   - On success, delete the outbox row; on crash or Redis failure, a background sweep loop (guarded by `LockCronJob("session_revocation_sweep")`) retries due `session_revocation_outbox` rows idempotently with exponential backoff until cleared.

---

## 2. Distributed Lock & Atomic Lease-Verified Publish Engine (`CACHE45-独审-02` Closed, `06` Refined)

### 2.1 Unified Entry Point, Hash-Tagged `v2` Keys & Envelope

- All 17 rebuildable shared cache families route through `CacheClient::get_or_load_locked<T, F, Fut>(spec, loader)` in `rhenium-infra/src/cache/`. Business crates MUST NOT use unguarded `get_json`/`set_json` miss paths.
- **Canonical Key Format**:
  - Data key: `rhenium:cache:v2:{<canonical_tag>}:d`
  - Lock key: `rhenium:cache:v2:{<canonical_tag>}:l` (registered in `RedisKey::CacheV2Lock`, `is_lock_key() == true`)
  - Matching `{<canonical_tag>}` hash tags keep lock and data keys in the same slot (Cluster-ready key layout).
- **Envelope (`CacheEnvelope<T>`)**:
  ```rust
  #[derive(Serialize, Deserialize)]
  pub struct CacheEnvelope<T> {
      pub schema_ver: u16,            // = 1
      pub epoch_tuple: String,        // canonical exact-equality epoch signature (e.g. "e12_3_8")
      pub published_at_ms: i64,
      pub valid_until_ms: Option<i64>, // absolute wall-clock expiry for time-bounded entries (authz, midnight-bounded overview)
      pub entry: CacheEntry<T>,       // Found(T) | NotFound
  }
  ```
  - Corrupt or unrecognized schema bytes are logged (`warn`) and treated as cache miss.

### 2.2 Coalescing, Coupled Lease Lifecycle & Atomic Lua Publish

1. **Fast Path**: `GET data_key` distinguishes `Hit`, `Miss`, and `RedisError`. On `Hit`, verify `schema_ver == 1`, `epoch_tuple == expected_epoch_tuple`, and (if present) `now_ms < valid_until_ms` before returning!
2. **In-Process Singleflight**: Deduplicates concurrent requests within one `rhenium-api` process to 1 contender; **zero persistent L1 cache** (removed immediately on completion).
3. **Cross-Instance Lease & Coupled Parameters (`CacheConfig::validate()`)**:
   - `lock_lease_ms`: default `5000` (bounds `2000..=60000`).
   - `lock_renew_interval_ms`: default `1500` (validated strictly `>= 250 && lock_renew_interval_ms * 2 < lock_lease_ms`; prevents invalid combinations like 1s lease with 2s renew).
   - `loader_deadline_ms`: default `8000` (bounds `500..=60000`).
   - `lock_wait_budget_ms`: default `3000` (bounds `100..=30000`).
   - **Leader**: `SET lock_key <uuid_v4> NX PX <lock_lease_ms>` → Double-Check `GET data_key` → run `loader()` under `loader_deadline_ms` with background `renew_lock` every `lock_renew_interval_ms` (if renewal returns `false`, flag lease lost & abort/discard publish).
   - **Publish-Time `valid_until` Check**: If `valid_until_ms` is set, recompute `remaining_ms = valid_until_ms - now_ms()` right before publishing; if `remaining_ms <= 0`, **do NOT publish** (release lock and re-evaluate once under fresh boundary!). Pass `min(ttl_ms, remaining_ms)` as `PX` to Redis.
   - **Single Atomic Lua Lease-Verified Publish + Conditional Release** (`KEYS[1] = lock_key`, `KEYS[2] = data_key`):
     ```lua
     if redis.call('GET', KEYS[1]) ~= ARGV[1] then
         return 0
     end
     redis.call('SET', KEYS[2], ARGV[2], 'PX', tonumber(ARGV[3]))
     redis.call('DEL', KEYS[1])
     return 1
     ```
     *(Cross-epoch isolation is guaranteed by embedding the canonical `epoch_tuple` into both `KEYS[1]` and `KEYS[2]`, plus exact `epoch_tuple` equality check on read; lease verification prevents a paused old holder from overwriting a newer publish of the same key or deleting the new holder's lock.)*
   - **Lost Lease**: Returns `0` → Leader does NOT write or delete lock; re-reads `KEYS[2]` once if valid, else returns `503 ServiceUnavailable`.
   - **Errors & Cancellation**: Subject-independent `NotFound` (`404`) published with `negative_ttl_secs` (`30s`); other `4xx` preserved verbatim (not cached except explicit `AuthzDecision::Deny`); `5xx` never cached; RAII drop guard spawns bounded best-effort `release_lock` on cancel; crash bounded by `lock_lease_ms`.
   - **Follower**: Zero DB loader calls; async jittered backoff (`25ms → 50ms → 100ms`, budget `3000ms`), re-checking `GET data_key` (and attempting takeover if lock vanished). Honest crash bound: if Leader crashes immediately after acquiring a `5000ms` lease, `3000ms` waiters deterministically return `503 ServiceUnavailable`; callers arriving after `5000ms` take over cleanly.

### 2.3 Honest Redis Topology & Failure Model (`CACHE45-独审-06`)

- **Verified Deployment Scope**: Multi-instance `rhenium-api` sharing a **single-endpoint Redis Standalone or managed Sentinel/primary proxy** via existing `REDIS_URL` (`redis::Client::open` + `ConnectionManager` in `rhenium-api/src/main.rs:496-504`).
- **Forward Compatibility Note**: `v2` cache keys use same-slot `{canonical_tag}` hash tags, **explicitly noting** that native Redis Cluster / Sentinel driver integration and `SessionStore` multi-key Cluster slot alignment are **out of scope** and NOT claimed as verified in this change.
- **Redis Error Handling**: Distinguish `RedisError` from `Miss`. On `RedisError`: auth/authz fails closed (`503 ServiceUnavailable`, consistent with `LoginToken` requiring Redis); non-authz static reads degrade via local singleflight to PostgreSQL with warn/metric.

---

## 3. 15-Minute Endpoint Authorization Decision Cache (`CACHE45-独审-03`)

### 3.1 Hard 900s Ceiling, Absolute `valid_until`, and Snapshot-Epoch Mismatch Guard

- **TTL Ceiling (Future-Only Boundaries)**: `valid_until_ms = min(evaluated_at_ms + authz_max_ttl_secs * 1000, min_future_boundary_ms)` where `authz_max_ttl_secs <= 900` (hard non-sliding ceiling; no upward jitter; optional anti-stampede jitter may only subtract) and **`min_future_boundary_ms` considers ONLY strictly future timestamps (`boundary > evaluated_at_ms`)** so already-passed timestamps (e.g. `contest.start_time` during `running` phase) never collapse TTL to zero.
- **Double Boundary Enforcement**: Checked both at **publish time** (`remaining_ms = valid_until_ms - now_ms()`) AND at **cache hit time** (`now_ms() < envelope.valid_until_ms`). Cross-boundary reads never return stale decisions.
- **Hot-Path Input Acquisition (Explicit Accounting — Owner `e780` Confirmed Two-Layer Split)**:
  - Auth/RBAC entry middleware executes **1 narrow authoritative PK query** (`user_session(uid)`, `user_authz(uid)`, `rbac_global`, `user_account.expire_at`) reused by `auth:active` and all entry RBAC/composite checks in the same request.
  - Resource-scoped routes execute **1 additional narrow authoritative PK query** retrieving the resource's dependency epochs plus minimal routing/boundary projection from PG primary: `contest (start_time, end_time)` (deriving `phase_bucket ∈ {0:upcoming, 1:running, 2:ended}`), or `submission (problem_id, user_id, contest_id)` (for `submission:detail`).
  - These narrow PK lookups (1 per entry-only request, 2 per resource-scoped request, separate from business cache epoch reads) are explicitly logged and counted as `authoritative_epoch_queries` (distinct from `business_loader_calls`, `entry_authz_loader_calls`, and `resource_authz_loader_calls`).
- **Snapshot-vs-Key Mismatch Guard**: Inside the `REPEATABLE READ` authz loader, compare the snapshot's read epoch tuple against the cache key's expected epoch tuple. If a write committed in between, **discard the load without publishing** and retry with the fresh epoch tuple (bounded to 2 retries; fails `503` if still racing) — never combining an older `AuthzContext` with newer business rows.
- **Unified `AuthzContext`**: Shared across Axum middlewares and domain services so services never read stale `AuthSession.roles/perms` after middleware checked cached decisions.

### 3.2 Complete 3-Column Authorization Matrix (Entry Policy / Resource Decision / Per-Request Dynamic Re-check)

All `ErrorCode` values below match `rhenium-core/src/error.rs` verbatim (no invented codes):

| Operation Group | 1. Entry Auth/RBAC Policy (Cached `<= 900s`) | 2. Resource Decision Policy (Cached `<= 900s`) | 3. Per-Request Dynamic / Tx Re-check (NOT Cached) | Epoch Deps & Boundary Clamp | Exact Return Codes & Projection |
| --- | --- | --- | --- | --- | --- |
| **Auth-Only Reads** (`/api/languages`, `/api/tags`, `/api/notices*`, `/api/system/config`, `/api/users/rank`, `/api/users/{id}`, `/api/users/me`) | `auth:active(uid)` (after `LoginToken` + `user_session` check) | — | — | `user_session(uid)`, `user_authz(uid)`; clamp `expire_at` | `Allow(())` / `Deny(401 AuthTokenExpired)` (disabled/expired revokes session → `401`) |
| **Pure Global RBAC Exact/Prefix** (all `/api/admin/*` exact/prefix routes using real `rhenium_auth::perm::*` constants, e.g. `monitor:view/manage`, `notice:view/manage`, `tag:manage`, `system_config:view/update`, `judge:rejudge`, `user:view:all`, `problem:create`, `problem:view:all`, `role:view`, `role:view:all`, `role:update`, `role:assign`, `perm:view`, `perm:manage`) | `rbac:exact:<P>(uid)` / `rbac:prefix:<P>(uid)` | — | Sensitive writes re-verify authoritative `user_authz`/`rbac_global` inside tx if mutated after pre-check | `rbac_global`, `user_session(uid)`, `user_authz(uid)`; clamp future `expire_at` | `Allow(())` / `Deny(401 AuthTokenExpired \| 403 PermForbidden)` |
| **Composite Middleware Guards** (`contest_admin_read`, `contest_admin_write`, `problem_upload`, `contest_upload`) | `rbac:comp:<name>(uid)` | — | Upload handlers check file limits/magic bytes dynamically | `rbac_global`, `user_session(uid)`, `user_authz(uid)`; clamp future `expire_at` | `Allow(())` / `Deny(403 PermForbidden)` |
| **Issue Reads, Updates, Comments & Moderation** (`GET /api/issues/{id}`, `PUT /api/issues/{id}`, `POST /api/issues/{id}/comments`, `DELETE /api/admin/issues/*`) | `auth:active` (or `rbac:exact:issue:manage` on admin deletes) | **Separate policies**: (a) `issue:view(uid, iid)` → `Allow(()) \| Deny(404 IssueNotFound)` (`is_visible \|\| author \|\| issue:view:all`); (b) `issue:edit_role(uid, iid)` → `Allow(Manager \| Owner) \| Deny(404 IssueNotFound \| 403 PermResourceOwnershipRequired)` (`issue:manage` → `Manager`, else `uid == author` → `Owner`); (c) `issue:comment_role(uid, iid)` → `Allow({ is_manager }) \| Deny(404 IssueNotFound)` (any caller passing `can_view_issue`, NOT author-only!) | **Closed-issue (`status == 4`) tx check**: on `PUT /api/issues/{id}`, `status == 4` rejects **`Owner` ONLY** (`400 BadRequest`) while **`Manager` (`issue:manage`) IS ALLOWED**; on `POST .../comments`, `status == 4` rejects **non-`issue:manage` ONLY** (`400 BadRequest`) while **`issue:manage` IS ALLOWED** (`issue/service.rs:36-43, 453-458`) | `rbac_global`, `user_authz(uid)`, `issue_create`, `issue_meta(iid)`; clamp future `expire_at` | `404 IssueNotFound`, `403 PermResourceOwnershipRequired`, `400 BadRequest` (closed for non-manager) |
| **Problem Public View & Manage** (`GET /api/problems/{id}`, `PUT /api/admin/problems/{id}`, `/api/admin/problems/{id}/testcases*`) | `auth:active` / `rbac:prefix:problem:update` / `rbac:prefix:problem:testcase:manage` | `problem:view(uid, pid)` → `Allow({ can_see_all }) \| Deny(404 ProblemNotFound \| 403 ProblemHidden)`; `problem:owner_manage(uid, pid, scope)` → `Allow(()) \| Deny(404 \| 403 PermResourceOwnershipRequired)` | Problem & testcase writes lock `problem FOR UPDATE` and re-verify ownership + active-contest lock inside tx | `rbac_global`, `user_authz(uid)`, `problem_create`, `problem_display(pid)`; clamp future `expire_at` | `404 ProblemNotFound`, `403 ProblemHidden`, `403 PermResourceOwnershipRequired` |
| **Contest Overview** (`GET /api/contests/{id}`) | `auth:active` | `contest:overview(uid, cid, phase)` → `Allow({ role, enrolled, redact_protected, can_manage, can_edit_core }) \| Deny(404 ContestNotFound \| 403 ContestAccessDenied)` | `can_join` computed dynamically from `phase` | `rbac_global`, `user_authz(uid)`, `contest_create`, `contest_meta(cid)`, `contest_rel(cid)`; clamp future `(expire_at, start_time, end_time)` | `404 ContestNotFound`, `403 ContestAccessDenied` |
| **Contest Content Read** (`GET /api/contests/{id}/{rank,problems,problems/{seq},announcements}`) | `auth:active` | `contest:content_read(uid, cid, phase)` → `Allow({ role, enrolled, hide_admin_in_rank, open_case_result, code_share }) \| Deny(404 ContestNotFound \| 403 ContestAccessDenied \| 403 ContestNotStarted)` | Shared across `rhenium-contest` & `rhenium-submission` via `rhenium-infra` read adapter | Same as Contest Overview; clamp future `(expire_at, start_time, end_time)` | `404 ContestNotFound`, `403 ContestAccessDenied`, `403 ContestNotStarted` |
| **Submission Contest List** (`GET /api/submissions?contest_id={id}`) | `auth:active` | `submission:contest_list(uid, cid, phase)` → **`has(submission:view:all)` bypasses contest content guard (`Allow({ view_all: true })`, parity with `query/list.rs:64`)**; otherwise evaluates `contest:content_read(uid, cid, phase)` | Cursor query runs in `REPEATABLE READ READ ONLY` | Same as Contest Overview; clamp future `(expire_at, start_time, end_time)` | `200`, `404 ContestNotFound`, `403 ContestAccessDenied`, `403 ContestNotStarted` |
| **Contest Submit** (`POST /api/submissions` with `contest_id`) | `auth:active` | `contest:submit(uid, cid, phase)` → `Allow({ role }) \| Deny(404 ContestNotFound \| 403 ContestAccessDenied \| 403 ContestNotStarted \| 403 ContestEnded)` (staff allowed in `upcoming`/`running`; non-staff enrolled only in `running`) | Final write re-checks enrollment, phase & language intersection via `FOR SHARE` snapshot in tx | Same as Contest Overview; clamp future `(expire_at, start_time, end_time)` | `404 ContestNotFound`, `403 ContestAccessDenied / ContestNotStarted / ContestEnded` |
| **Contest Clarifications (Split Mutually-Exclusive Policies!)** (`GET/POST /api/contests/{id}/clarifications*`) | `auth:active` | **4 distinct policies (NEVER share denial keys)**: (a) `contest:clarify_list(uid, cid, phase)`: `content_read` + (`role == None` requires `enrolled`) — allows enrolled participants in **`running` AND `ended`** (`200`), rejects `upcoming` (`403 ContestNotStarted`); (b) `contest:clarify_create(uid, cid, phase)`: `check_visibility` + `require_enrolled` + **`require_running`** (`ended` → `403 ContestEnded`, `upcoming` → `403 ContestNotStarted`); (c) `contest:clarify_reply_role(uid, cid, phase)`: caches only `(role.can_manage(), enrolled, is_visible)` — staff (`can_manage`) allowed in **any phase**; non-staff requires `enrolled` + `running` | **Dynamic / Mutating tx checks**: `GET .../clarifications/{tid}` mutates unread counts inside tx (`lock_access` + `lock_thread`, non-owner/unenrolled non-staff → `404 ClarificationNotFound`, NOT cached as final decision); `POST .../messages` locks contest + thread in tx, checks `staff_reply \|\| (owner && enrolled)` (`404 ClarificationNotFound`), `status != 2` (`400 BadRequest` for all), and `!staff_reply => require_running` (`403 ContestNotStarted / ContestEnded`) | Same as Contest Overview; clamp future `(expire_at, start_time, end_time)` | `200`, `404 ContestNotFound / ClarificationNotFound`, `403 ContestAccessDenied / ContestNotStarted / ContestEnded`, `400 BadRequest` |
| **Contest Staff Tiers** (`/api/admin/contests/{id}/*`) | `rbac:comp:contest_admin_read/write` | `contest:staff_<view\|manage\|full>(uid, cid)` → `Allow({ role }) \| Deny(404 ContestNotFound \| 403 PermResourceOwnershipRequired)` | Contest mutations acquire `lock_access` (`FOR UPDATE`) and re-verify authoritative `role` in tx | Same as Contest Overview; clamp future `expire_at` | `404 ContestNotFound`, `403 PermResourceOwnershipRequired` |
| **Submission Detail & Status** (`GET /api/submissions/{id}`, `/status`) | `auth:active` | `submission:detail(uid, sid, phase?)` → `Allow(DetailVisibility { code, cases, error }) \| Deny(404 SubmissionNotFound \| 404 ContestNotFound \| 403 ProblemHidden \| 403 ContestAccessDenied \| 403 ContestNotStarted)`. **Explicit exceptions preserved**: (a) `submission:view:all` allows all hidden/contest submissions with full visibility; (b) practice hidden problem (`visibility = 2`) **allows `is_author` or `problem:view:all`** (`rhenium-submission/src/query/detail.rs:52-80`) | Immutable `(problem_id, author_id, contest_id)` fetched in narrow authoritative query; never delegates blindly to `problem:view` | `rbac_global`, `user_authz(uid)`, `problem_display(pid)`, optional `contest_meta(cid)` + `contest_rel(cid)`; clamp future `(expire_at, contest_times?)` | `404 SubmissionNotFound / ContestNotFound`, `403 ProblemHidden / ContestAccessDenied / ContestNotStarted`, exact `DetailVisibility` |

### 3.3 Authoritative Transactional Write Verification

Every mutating write transaction verifies authoritative DB state directly (never relying on pre-check `AuthSession.perms` alone if a revoke raced in between):
- **Contest / Announcement / Clarification writes**: `lock_access` (`SELECT id FROM contest WHERE id = $1 FOR UPDATE`) + authoritative user role/perm check + in-tx `bump_cache_epoch`.
- **Problem / Testcase writes**: `SELECT ... FROM problem WHERE id = $1 FOR UPDATE` + authoritative ownership/perm check + in-tx `bump_cache_epoch(problem_display)` (and `judge_version + 1` / `contest_problem_proj(cid)` where applicable).
- **Issue writes**: Lock the target issue row (`SELECT ... FROM issue WHERE id = $1 FOR UPDATE`) and re-verify per §3.2: updates check author or `issue:manage`, comments check issue visibility (`can_view_issue`), both enforce the closed-issue (`status == 4`) restriction **only for non-managers** (`issue:manage` is permitted on closed issues), and admin deletes verify `issue:manage`; bump `issue_meta(iid)` (and `issue_create` on create) in-tx.
- **Submission creation (`POST /api/submissions`)**: Explicit `SET TRANSACTION ISOLATION LEVEL READ COMMITTED` transaction acquiring `FOR SHARE` row locks on `contest` (when present) and `problem` before verifying user active status, problem/contest access, language intersection, and authoritative `problem.judge_version` (does NOT acquire an exclusive contest lock, while `FOR SHARE` waits for any concurrent exclusive writer such as `remove_participant` / `replace_collaborators` and `READ COMMITTED` ensures post-lock checks observe the latest committed state; read-only cache loaders remain `REPEATABLE READ`).
- **RBAC & User admin writes**: `lock_sysadmin_role` (`FOR UPDATE`) + target row `FOR UPDATE` + in-tx `bump_cache_epoch` (`user_session`, `user_authz`, `rbac_global`, `sysadmin_members`, `user_profile`) + `session_revocation_outbox` enqueue + post-commit conditional Lua revocation.
- **Rejudge (`POST /api/admin/rejudge`)**: Deterministic ascending row locks on submissions/problems/users + in-tx `bump_cache_epoch(contest_rank, cid)` + `bump_cache_epoch(user_profile, uid)` + post-commit cleanup.

---

## 4. Full Cache Registry (17 Families) & Dependency Closure (`CACHE45-独审-05`)

**Shared Payload Rule**: Requester-specific fields (`caller.is_solved`, `caller.solved_count` on contest overview, `caller.progress` on contest lineup, `caller.is_registered`, `caller.can_manage`, `caller.can_edit_core`, `caller.can_join`, and unredacted protected-contest descriptions/languages for unjoined callers) MUST NEVER enter cross-requester shared cache payloads. Subject-owned public statistics (`UserRankPage` rows, `ContestRank` scoreboard rows, and `UserProfile(target_uid)` target statistics) are shared target projections, NOT requester-specific fields.

| # | Family | Hash-Tagged `v2` Key Pattern | TTL | Loader | All Writers & In-Tx Epoch Bumps | Epoch Deps | Negative Cache & Staleness |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `SystemConfigPublic` *(existing)* | `v2:{cfg_pub:e<v>}:d` | 15m (<=900s) | `rhenium-user::config` | `PUT /api/admin/system-configs/{k}` → `config_public` (+ post-commit `DEL`) | `config_public` | None; immediate via epoch |
| 2 | `NoticeList` *(existing)* | `v2:{notice_list:e<v>}:d` | 10m (<=600s) | `rhenium-user::notice` | `POST/PUT/DELETE /api/admin/notices*` → `notices_global` (+ post-commit `DEL`) | `notices_global` | None; immediate via epoch |
| 3 | `NoticeInfo` *(existing)* | `v2:{notice:<id>:e<vg>_<vi>}:d` | 15m (<=900s) | `rhenium-user::notice` | `POST` → `notices_global`; `PUT/DELETE` → `notices_global`, `notice_item(id)` (+ post-commit `DEL`) | `notices_global`, `notice_item(id)` | `NotFound` 30s (missing or hidden); immediate via epoch |
| 4 | `UserProfile` *(existing)* | `v2:{user_prof:<uid>:e<vc>_<vu>}:d` | 10m (<=600s) | `rhenium-user::profile` | `register`/`create`/`import` → `user_create`; `update_me`/`avatar`/`admin update`/`roles`/`role_perms`/`judge consumer`/`rejudge` → `user_profile(uid)` (+ post-commit `DEL`) | `user_create`, `user_profile(uid)` | `NotFound` 30s (missing user). **Honest bound**: target's own fields = immediate; relative `stats.rank` shift caused by *other* users solving = bounded by `<= 600s` TTL |
| 5 | `UserRankPage` *(existing)* | `v2:{user_rank:p<page>}:d` | **15s fixed** | `rhenium-user::profile` (`page_size=20` only) | None (TTL-bounded) | None | None; `<= 15s` TTL |
| 6 | `AllLanguages` *(existing)* | `v2:{langs:e<v>}:d` | 30m (<=1800s) | `rhenium-problem::language` | Seed/migration (`languages_global`) | `languages_global` | None; immediate via epoch |
| 7 | `ContestRank` *(existing)* | `v2:{contest_rank:<cid>:e<vr>_<vs>}:d` | **15s fixed** *(default preserved)* | `rhenium-contest::rank` | `join`, `add/remove participant`, `replace_collaborators`, `update_contest`, `judge consumer` (contest terminal), `rejudge` (affected contests), `update_problem` (title change on bound contests) → `contest_rank(cid)`; `update_user_roles` (when `sysadmin` added/removed) → `sysadmin_members` (+ post-commit `DEL`) | `contest_rank(cid)`, `sysadmin_members` | None (guard runs before rank load); immediate via epoch + 15s TTL |
| 8 | `AuthzDecision` *(new)* | `v2:{authz:<pol>:<uid>:<res>:e<eps>:p<ph>}:d` | **min(900s, boundary)** | `rhenium-auth` / domain adapter | All RBAC, user, issue, problem, contest write paths per §3.2 | Per §3.2 table | Cached as `Deny(404/403/401)` per §3.2; immediate via epoch + `valid_until` |
| 9 | `AllEnabledTags` *(new)* | `v2:{tags_en:e<v>}:d` | 15m (<=900s) | `rhenium-problem::tag` (`keyword=None, enabled_only=true`) | `POST/PUT/DELETE /api/admin/tags*` → `tags_global` | `tags_global` | None; immediate via epoch |
| 10 | `ProblemStaticDetail` *(new)* | `v2:{prob_st:<pid>:e<vc>_<vp>_<vt>_<vl>}:d` | 15m (<=900s) | `rhenium-problem::catalog` (static statement/limits/langs/tags; NO `spj_code`/`compile_command`/requester `is_solved`/stats) | `create` → `problem_create`; `update` → `problem_display(pid)`; `tag CRUD` → `tags_global` | `problem_create`, `problem_display(pid)`, `tags_global`, `languages_global` | `NotFound` 30s (DB missing only, NEVER `403 ProblemHidden`); immediate via epoch |
| 11 | `ProblemJudgeInfo` *(new)* | `v2:{prob_judge:<pid>:jv<jv>}:d` | 30m (<=1800s) | `rhenium-submission::submit` (bound to **authoritative `problem.judge_version`** read inside submit tx) | Judge-config `PUT /api/admin/problems/{id}` + all 5 testcase mutation paths (`testcase/{mutation_handlers,archive_handlers}`) → `problem.judge_version + 1` | Authoritative `problem.judge_version` (NEVER 15m authz cache) | None; immutable per `judge_version` |
| 12 | `ProblemTestcaseInfo` *(new)* | `v2:{prob_tc:<pid>:jv<jv>}:d` | 30m (<=1800s) | `rhenium-submission::submit` (metadata/paths/hashes only; **testcase bytes NEVER enter Redis**, `ARCH-独审-01`) | Same as #11 (`problem.judge_version + 1`) | Authoritative `problem.judge_version` | None; immutable per `judge_version` |
| 13 | `ContestInfoStatic` *(new)* | `v2:{c_info:<cid>:e<vc>_<vm>_<vl>}:d` | 15m (<=900s) | `rhenium-contest::views` (static title/desc/creator/langs/problem_count/flags; caller projects `redact_protected`, `phase`, `can_join`, `solved_count`, `is_registered`) | `create` → `contest_create`; `update` → `contest_meta(cid)` (+ post-commit `DEL ContestInfo`); creator nickname change → `contest_meta` for creator's contests | `contest_create`, `contest_meta(cid)`, `languages_global` | `NotFound` 30s (DB missing only); immediate via epoch |
| 14 | `ContestAnnouncements` *(new)* | `v2:{c_ann:<cid>:e<v>}:d` | 15m (<=900s) | `rhenium-contest::announcement` | `POST/PUT/DELETE` contest announcement → `contest_announcements(cid)` (+ post-commit `DEL`) | `contest_announcements(cid)` | None; immediate via epoch |
| 15 | `ContestProblemListStatic` *(new)* | `v2:{c_plist:<cid>:e<vm>_<vpp>_<vl>}:d` | 15m (<=900s) | `rhenium-contest::problem` (ordered lineup, titles, `COALESCE` overrides, internal lang intersection; requester `progress` & submission counts merged separately; **`B5-独审-03` DTO field NOT added here**) | `update_contest` → `contest_meta(cid)`, `contest_problem_proj(cid)` (+ post-commit `DEL ContestProblemLimits`); `update_problem(pid)` → bumps `contest_problem_proj(cid)` for all bound `cid` | `contest_meta(cid)`, `contest_problem_proj(cid)`, `languages_global` | None; immediate via epoch |
| 16 | `ContestProblemDetailStatic` *(new)* | `v2:{c_pdet:<cid>:<seq>:e<vm>_<vpp>_<vl>}:d` | 15m (<=900s) | `rhenium-contest::problem` (statement, examples, hint, `COALESCE` overrides isolated per `(cid, pid)`, intersected enabled langs; NO `spj_code`/`compile_command`) | Same as #15 | `contest_meta(cid)`, `contest_problem_proj(cid)`, `languages_global` | `NotFound` 30s (missing `seq` in contest); immediate via epoch |
| 17 | `MonitorOverviewShared` *(new)* | `v2:{mon_ov:tz<off>:d<day>}:d` | **min(3s, secs_to_midnight)** | `rhenium-monitor::overview` (shared PG summary/verdicts/languages/hourly/active_contests + online_users/queue/stuck_count, beneath `<= min(2s, secs_to_midnight)` local `moka` cache so combined age `<= 5s` and **both layers clamped to local midnight**; per-node judger probes merged outside) | None (TTL-bounded, both layers clamped to local midnight) | `tz_offset_mins`, `local_day_bucket` | None; `<= 5s` combined age, `0s` post-midnight bleed |

---

## 5. Rollout, Safe Rollback & Per-Block Cross-Process Verification (`CACHE45-独审-06`)

### 5.1 Configuration (`[cache]` in `ApiConfig`, rejected by `JudgerConfig`)

- `v2_read_enabled: bool` (default `true`; strictly scoped to **rebuildable business/authz caches ONLY** — when `false`, reads bypass Redis directly to authoritative PostgreSQL without reading stale legacy fixed keys, and **NEVER skips authentication, protected login issuance, or `user_session` epoch verification**)
- `lock_lease_ms: u64` (default `5000`, `2000..=60000`)
- `lock_renew_interval_ms: u64` (default `1500`, validated `>= 250 && lock_renew_interval_ms * 2 < lock_lease_ms`)
- `lock_wait_budget_ms: u64` (default `3000`, `100..=30000`)
- `loader_deadline_ms: u64` (default `8000`, `500..=60000`)
- `negative_ttl_secs: u64` (default `30`, `1..=300`)
- `authz_max_ttl_secs: u64` (default `900`, `1..=900`)

### 5.2 Controlled Pool Cutover, Safe Bypass Rollback & Re-Upgrade Barrier (`CACHE45-独审-06`)

There is **no** mixed fixed-0 signing mode and **no** unsupported rolling mix of pre-`0006` and post-`0006` binaries. Every post-`0006` binary unconditionally runs the full `user_session` epoch verification, protected monotonic login issuance (`§1.3`), and `session_revocation_outbox` protocol. **One single cutover path is supported** (requiring a brief auth/write drain window — NOT claiming unconditional zero-downtime):

1. **Step 1 — Additive Schema Migration**: Apply `db/migrations/0006_cache_version_epochs.sql` (purely additive; existing pre-`0006` pool is unaffected).
2. **Step 2 — Pre-Warm Standby New Pool (0% Ingress Traffic)**: Start the new `rhenium-api` pool with `CACHE_V2_READ_ENABLED=false` (all nodes ready with full `user_session` enforcement and PG bypass reads for business caches). Keep ingress at **0%** on the new pool so zero `user_session` increments can occur while the old pool still handles traffic.
3. **Step 3 — Brief Drain Barrier (Pause/Queue → Drain Old Pool to 0 In-Flight Logins & Writes)**:
   - Pause/queue incoming traffic (or stop routing new requests to the pre-`0006` pool), wait until **all in-flight legacy login and revoking-write requests on the old pool drop to `0`**, and confirm any pending legacy revocations have finished.
   - **Hard Abort Gate**: If the drain times out while any pre-`0006` login or revoking write is still in flight, **ABORT cutover** — do NOT shift traffic to the new pool and do NOT permit the first `user_session` increment.
4. **Step 4 — Switch 100% Ingress to New Pool (`v2_read_enabled = false`)**:
   - Once 0 pre-`0006` nodes and 0 in-flight legacy logins/writes are confirmed, switch 100% of traffic to the new pool. First `user_session` increments are now permitted; after any `user_session >= 1` exists, no fixed-0 or legacy unversioned issuance path is ever permitted.
5. **Step 5 — Enable `v2` Business/Authz Cache Reads**:
   - Flip `CACHE_V2_READ_ENABLED=true` across the new pool (safe rolling reload since every instance already runs identical epoch & session protocols).
6. **Routine Safe Rollback (Minimum Compatible Rollback Floor = `>= 0006` Binary)**:
   - Flip `CACHE_V2_READ_ENABLED=false` across all instances → immediately stops reading `v2` caches and serves direct authoritative PG reads (never reading stale legacy fixed keys), while **preserving full `user_session` epoch verification, protected login issuance, and `session_revocation_outbox` draining**.
7. **Emergency Downgrade to Pre-`0006` Binary & Re-Upgrade Barrier**:
   - Requires the same brief maintenance drain barrier: (a) stop `v2` reads (`v2_read_enabled = false`) and pause/queue traffic until in-flight new-pool writes finish, (b) drain `session_revocation_outbox` to `0` rows so all revoked tokens are physically removed, (c) purge rebuildable legacy & `v2` cache prefixes (preserving `rhenium:auth:*`, `rhenium:judge:*`, `rhenium:submission:*`), (d) switch traffic onto pre-`0006` binaries.
   - **Re-Upgrade Barrier**: Before cutting back to a post-`0006` pool after any pre-`0006` binary served logins, execute Step 3 (drain pre-`0006` pool to 0 in-flight logins/writes), purge `rhenium:cache:v2:*`, advance singleton epochs, and conditionally evict any legacy `session_epoch: None` tokens belonging to users whose `user_session >= 1` (requiring clean re-login — **NEVER** relaxing `None` acceptance when `user_session >= 1`).

### 5.3 Per-Block Cross-Process Acceptance Suite (>= 2 Independent `rhenium-api` Processes)

All tests below run against **>= 2 independent `rhenium-api` processes** sharing 1 PostgreSQL + 1 Redis. Every test logs `business_loader_calls`, `entry_authz_loader_calls`, `resource_authz_loader_calls`, `authoritative_epoch_queries`, `lock_waits`, `lock_timeouts`, `renew_failures`, `stale_publish_rejections`, and `p95`/`p99` latencies from one unified structured log:

- **Block 1 Verification (Engine + Existing 7 Shared Caches + Session Epoch/Issuance/Outbox + Cutover/Rollback)**:
  - Same-key 200-concurrency coalescing across 2 processes on `SystemConfigPublic`, `NoticeList`, `NoticeInfo`, `UserProfile`, `UserRankPage`, `AllLanguages`, `ContestRank`: `business_loader_calls == 1`, `lock_timeouts == 0`, `error_rate == 0%`, `p95 <= 200ms`, `p99 <= 500ms`.
  - Stale-lease publish drill (Leader A paused past `lock_lease_ms`, Leader B publishes, Leader A resumes): `stale_publish_rejections >= 1`, Leader B's value & lock preserved.
  - **Protected Login Issuance Race (`CACHE45-独审-08`)**: (a) `Login A (epoch 0) -> RBAC revoke (epoch 1) + cleanup -> Login B (epoch 1) -> Login A completes late`: B stays valid, `LoginUser` & `OnlineTokenIndex` point to B, A does NOT report 200 with a dead session; (b) `Login A (epoch 0) -> RBAC revoke (epoch 1) + cleanup -> no Login B -> Login A completes late`: zero stale epoch-0 online record remains; (c) normal same-epoch second login `B1(1) -> B2(1)` replaces B1 cleanly.
  - **Controlled Cutover Barrier & Rollback (`CACHE45-独审-06`)**: (a) In a 2-process cutover drill, pause an in-flight pre-`0006` legacy login before cutover and verify the drain gate **blocks** shifting traffic / starting the first `user_session` increment until in-flight legacy logins & revoking writes reach `0` (aborting on drain timeout); (b) after draining to `0` and switching 100% to the new pool, verify a revoked user re-logging in succeeds across all nodes without random 401s, pre-revocation tokens are rejected on auth-only routes, late operations never replace newer logins, and unrelated users stay online; (c) verify routine rollback flips only `v2_read_enabled = false` (never resurrecting a legacy-warm hidden notice, never weakening session-epoch checks); (d) verify Redis `FLUSHDB` + re-issued valid test session non-revival.
- **Block 2 Verification (15m Endpoint `AuthzDecision` Cache)**:
  - **Baseline Parity Test** (comparing cached path against the **original uncached baseline logic**, NOT two paths sharing the new evaluator): exact `200/400/401/403/404`, `ErrorCode`, side effects, and projections across:
    - RBAC exact/prefix/composite;
    - Issues (normal viewer, author, `issue:view:all`, `issue:manage` updating/commenting on closed `status=4` issue vs author/non-manager `400 BadRequest`);
    - Clarifications (same enrolled user post-contest executing **"create then list"** AND **"list then create"** → create `403 ContestEnded`, list `200`; staff replying in any phase vs participant `running`-only; detail unread-clearing tx);
    - Submissions (`submission:view:all` on contest list & hidden details; author viewing own hidden practice submission `200` while blocked on `GET /api/problems/{id}` `403 ProblemHidden`);
    - Contests (overview, content read, submit, staff tiers, hidden `404 ContestNotFound`).
  - Boundary drills: 899s vs 900s, publish crossing boundary (`valid_until` abort), future-only boundary calculation during `running` phase, contest `start_time` / `end_time`, reschedule, enroll/remove, `expire_at`, RBAC revoke across 2 processes, and concurrent revoke between pre-check and sensitive write tx.
  - **Separate Layer Concurrency Drills**: (a) 200 concurrent requests for **same** `(uid, policy, cid)` → `entry_authz_loader_calls == 1`, `resource_authz_loader_calls == 1`; (b) 200 **distinct** enrolled users cold-starting `GET /api/contests/{id}/rank` → `entry_authz_loader_calls <= 200`, `resource_authz_loader_calls <= 200` (each counted per unique `(uid, policy, res, epoch)` separately!), `contest_rank_loader_calls == 1`, `pool_acquire_timeouts == 0`, `error_rate == 0%`, `p95 <= 500ms`, `p99 <= 1500ms`.
- **Block 3 Verification (All 17 Families + End-to-End Matrix)**:
  - Verify `AllEnabledTags`, `ProblemStaticDetail`, `ProblemJudgeInfo`/`ProblemTestcaseInfo` (same problem across 2 contests + practice with distinct overrides & all 5 testcase mutation paths), `ContestInfoStatic`, `ContestAnnouncements`, `ContestProblemListStatic`, `ContestProblemDetailStatic`, and `MonitorOverviewShared` (2 processes hitting same timezone/day window execute `1` shared aggregation, node probes stay per-node, local midnight never reuses yesterday's totals across either local or shared layer).
  - Cross-entity invalidation & negative-cache drills: edit problem title → invalidates `ProblemStaticDetail`, `ContestProblemListStatic`, `ContestProblemDetailStatic`, and `ContestRank`; delete tag → invalidates `AllEnabledTags` & `ProblemStaticDetail`; `sysadmin` role toggle → invalidates `ContestRank`; create resource after `404` negative cache → immediately visible; controlled drain cutover + `v2_read` enable (`false` → `true`) and safe bypass rollback (`v2_read=false`).
