# Design: `rhenium-contest` Core Domain

## 1. Context & Architectural Boundaries

`rhenium-contest` owns the 8 competition tables in `db/migrations/0001_init.sql` (`contest`, `contest_problem`, `contest_user`, `contest_language`, `contest_collaborator`, `contest_notification`, `contest_clarification_thread`, `contest_clarification_message`), performs read-only joins to `problem`, `language`, `problem_language`, `user_account`, `user_role`/`role`, and `submission`, and appends administrative audits to `operation_log`.

Hard architectural boundaries:
- **Zero lateral domain dependency**: `rhenium-contest` depends only on `rhenium-core`, `rhenium-infra`, `rhenium-auth`, and workspace libraries (no `rhenium-user` or `rhenium-problem` dependency; zero new external crates). Protected contest passwords reuse `rhenium_auth::{hash_password, verify_password}`.
- **No `ts-rs` on HTTP DTOs**: Drop `ts-rs` from `rhenium-contest/Cargo.toml`; remove `ContestSummaryDto`, `/api/contest/ping`, and `contracts/ts/ContestSummaryDto.ts`.
- **Vertical feature directories (each file <= ~320 lines)**:
  ```
  backend/crates/rhenium-contest/src/
  ├── lib.rs              # 4 narrow FromRef route factories; no business SQL
  ├── shared.rs           # ContestPhase, access/staff guards, record_admin_operation, keyword_pattern
  ├── contest/            # mod.rs, catalog.rs, service.rs, participants.rs, dto.rs
  ├── problem/            # mod.rs, service.rs, dto.rs
  ├── announcement/       # mod.rs, service.rs, dto.rs
  ├── clarification/      # mod.rs, service.rs, dto.rs
  ├── rank/               # mod.rs, service.rs, dto.rs (pure compute_acm_scoreboard + DB loader + stats)
  └── upload/             # mod.rs, service.rs, dto.rs
  ```

## 2. Decisions

### D1. Three-Tier Contest Staff Model & End-User Access Matrix
- **Dynamic Contest Phase** (derived from server `UtcDateTime::now()` vs `start_time`, `end_time`):
  - `upcoming`: `now < start_time`
  - `running`: `start_time <= now < end_time`
  - `ended`: `now >= end_time`
- **Staff Tiers**:
  1. **Full Manager (`FullManage`)**: `PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL)` (includes `sysadmin` and `admin`) OR (`actor.user_id == contest.creator_id` AND `PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE)`). May edit core settings/schedule/password/visibility, problem lineup & limit overrides, allowed languages, collaborators, participants, announcements, clarifications, and view all admin views/previews.
  2. **Contest Collaborator (`Collaborator`)**: row exists in `contest_collaborator (contest_id, user_id)`. May preview contest/problems/rank before `start_time`, view admin contest detail & statistics, manage participants (`contest_user`), CRUD contest announcements (`contest_notification`), and view/reply/close/reopen all clarifications (`contest_clarification_*`). Attempting core `PUT /api/admin/contests/{id}` or `PUT /api/admin/contests/{id}/collaborators` returns `403 PermResourceOwnershipRequired`.
  3. **Global Read Viewer**: `PolicyGuard::has_permission(actor, perm::CONTEST_VIEW_ALL)` grants read-only access to hidden contests, admin list/detail, pre-start previews, rank, and statistics.
- **End-User Contest Content Guard** (applied to `GET /api/contests/{id}/problems`, `/problems/{seq}`, `/announcements`, `/rank`):
  1. Contest missing -> `404 ContestNotFound`.
  2. `contest.is_visible == false` and caller is not `FullManage` / `Collaborator` / `contest:view:all` -> `404 ContestNotFound`.
  3. If caller is `FullManage` / `Collaborator` / `contest:view:all` -> **permitted** (including `upcoming` pre-start preview).
  4. If `access_mode == "public"` and `now >= end_time` (`ended`): **permitted** for anonymous and any authenticated visitor (post-contest read-only review).
  5. Otherwise (`private`, `protected`, or non-ended `public`):
     - No authenticated session -> `401 AuthUnauthorized`.
     - Caller not in `contest_user` -> **`403 ContestAccessDenied`**.
     - `now < start_time` -> **`403 ContestNotStarted`**.
- **Contest Hall (`GET /api/contests`) & Overview (`GET /api/contests/{id}`)**:
  - Hall lists `is_visible = true` contests where `access_mode IN ('public', 'protected')` OR authenticated caller is in `contest_user` / `creator_id` / `contest_collaborator` / `contest:view:all`. `?joined=true` without session returns `401 AuthUnauthorized`.
  - Overview (`GET /api/contests/{id}`): `is_visible = false` returns `404 ContestNotFound` to non-staff; `private` contest returns `403 ContestAccessDenied` (or `401` if anonymous) to non-enrolled non-staff; unjoined `protected` contest returns metadata (`title`, `start_time`, `end_time`, `access_mode`, `has_password: true`, `is_registered: false`, `server_time`) with `description: None` and `languages: []` until joined (or staff), replacing legacy `/contest/join/{id}` cleanly.
- **Joining (`POST /api/contests/{id}/join`)**:
  - Rejects missing/hidden contest (`404 ContestNotFound`), `now >= end_time` (`403 ContestEnded`), `access_mode == "private"` (`403 ContestRegisterClosed`).
  - For `protected`, verifies `request.password` against `contest.password_hash` using `rhenium_auth::verify_password` (`403 ContestPasswordInvalid` on missing/mismatch).
  - Inserts `contest_user` (`409 ContestAlreadyRegistered` on unique conflict) and invalidates `RedisKey::ContestRank(cid)`.

### D2. Router Tiers & Route Factories
`rhenium-contest` exposes 4 narrow `FromRef` route factories:
1. `contest_optional_routes<S>()` (`PgPool`, `CacheClient`) -> mounted at `/api` in `optional_auth` (`GET /contests`, `GET /contests/{id}`, `GET /contests/{id}/problems`, `GET /contests/{id}/problems/{seq}`, `GET /contests/{id}/announcements`, `GET /contests/{id}/rank`).
2. `contest_authenticated_routes<S>()` (`PgPool`, `CacheClient`) -> mounted at `/api` in `authenticated` (`POST /contests/{id}/join`, `GET/POST /contests/{id}/clarifications`, `GET /contests/{id}/clarifications/{thread_id}`, `POST /contests/{id}/clarifications/{thread_id}/messages`).
3. `admin_routes<S>()` (`PgPool`, `CacheClient`) -> mounted at `/api/admin` in `authenticated`:
   - Read routes (`GET /contests`, `GET /contests/{id}`, `GET /contests/{id}/participants`, `GET /contests/{id}/statistics`) guarded at route level by `has_permission(CONTEST_VIEW_ALL) || has_permission(CONTEST_CREATE) || has_permission_prefix(CONTEST_UPDATE)` (rejecting ordinary `user` accounts that hold only participant `contest:view`).
   - `POST /contests/users/resolve` guarded at route level by `has_permission(CONTEST_CREATE) || has_permission_prefix(CONTEST_UPDATE)` so ordinary students holding `contest:view` cannot enumerate `student_no` PII.
   - `POST /contests` guarded at route level by `require_permission_middleware(perm::CONTEST_CREATE)`.
   - Operational/core write routes (`PUT /contests/{id}`, `POST/DELETE /contests/{id}/participants*`, `PUT /contests/{id}/collaborators`, `POST/PUT/DELETE /contests/{id}/announcements*`, `PUT /contests/{id}/clarifications/{thread_id}/status`) guarded at route level by `require_permission_prefix_middleware(perm::CONTEST_UPDATE)` plus service-level `FullManage` vs `FullManage | Collaborator` check.
   - **No `DELETE /api/admin/contests/{id}` route anywhere.**
4. `upload_authenticated_routes<S>()` (`PgPool`, `StoragePaths`) -> mounted at `/api` in `authenticated_uploads` (`POST /admin/uploads/contest`, requiring `has_permission(CONTEST_CREATE) || has_permission_prefix(CONTEST_UPDATE)`).

### D3. Contest Lineup Validation, Limit Overrides & Cache Isolation
- **Validation Bounds (matching `0001_init.sql`)**:
  - `title`: trimmed non-empty, `<= 128` chars (`VARCHAR(128)`), no NUL.
  - `description`: optional, no NUL (`<= 100_000` bytes).
  - `start_time < end_time` (otherwise `400 ValidationFailed`).
  - `access_mode`: `"public" | "protected" | "private"`.
    - Creating `"protected"` or switching from non-`"protected"` to `"protected"` requires trimmed non-empty `password` (`1..=64` chars, no control/NUL), hashed via `rhenium_auth::hash_password`.
    - Updating an existing `"protected"` contest with `password: None` preserves the existing `password_hash`; `Some("")` returns `400 ValidationFailed`; switching to `"public"` or `"private"` clears `password_hash = None`.
  - `language_ids`: non-empty deduplicated (`1..=50`), all must exist in `language` with `is_enabled = TRUE` (else `400 SubmissionLanguageUnsupported`).
  - `problems`: non-empty (`1..=52`), distinct `problem_id`s, contiguous `display_seq` `0..N-1` (or normalized/validated strictly `0..problems.len() as i32` without duplicates), optional overrides `time_limit_ms` (`100..=30_000`), `memory_limit_mb` (`16..=2_048`), `stack_limit_mb` (`16..=2_048`).
  - **Mandatory Language Intersection Check**: inside the transaction (`FOR SHARE`), every `problem_id` must exist in `problem` AND have at least one enabled language in `problem_language ∩ contest_language`; otherwise reject with `400 ValidationFailed`.
- **Contest-Scoped Problem Views & Cache Isolation**:
  - `GET /api/contests/{id}/problems/{seq}` reads the problem bound at `(contest_id, display_seq)` regardless of `problem.visibility` (so `visibility = 2` contest problems work seamlessly inside the contest), projects effective limits `COALESCE(cp.time_limit_ms, p.time_limit_ms)` (and memory/stack), returns enabled `problem_language ∩ contest_language` languages (never `compile_command`), and omits `spj_code`/`spj_language`.
  - Updating a contest invalidates `RedisKey::ContestInfo(cid)`, `RedisKey::ContestRank(cid)`, and `RedisKey::ContestProblemLimits { cid, pid }` for all union of old and new `problem_id`s.

### D4. Standard ICPC Scoreboard (`rank/`) & Statistics
- **Cache Policy**: `RedisKey::ContestRank(_)` uses `TtlPolicy::Fixed(Duration::from_secs(15))`. `GET /api/contests/{id}/rank` runs the End-User Contest Content Guard **before** calling `cache.get_or_load(RedisKey::ContestRank(cid), ...)` so `401`/`403`/`404` errors are never wrapped as `500 InternalError`.
- **Pure Scoreboard Engine (`pub fn compute_acm_scoreboard(...)`)**:
  - Considers only submissions where `contest_id = cid AND created_at >= start_time AND created_at <= end_time` and `problem_id` is in current `contest_problem`.
  - **Admin Exclusion (`hide_admin_in_rank == true`)**: builds `excluded_user_ids = {creator_id} ∪ collaborators ∪ users holding role 'sysadmin'`. Excluded users are omitted from both scoreboard rows and First Blood (`is_first_blood`) eligibility. When `hide_admin_in_rank == false`, all users participate normally.
  - **Ignored Statuses (0 solve, 0 penalty tries)**: `Pending (5)`, `Compiling (6)`, `Judging (7)`, `CompileError (-2)`, `SystemError (4)`, `Cancelled (-4)`, `SubmittedFailed (10)`.
  - **Penalty Statuses (+1 wrong try prior to first AC)**: `WrongAnswer (-1)`, `TimeLimitExceeded (1)`, `MemoryLimitExceeded (2)`, `RuntimeError (3)`, `PresentationError (-3)`.
  - **Accepted (`0`)**: first `Accepted` per `(user_id, problem_id)` sets `is_solved = true`, `solved_submission_id`, `solved_time_mins = ((sub.created_at - start_time).max(0)) / 60`, and adds `solved_time_mins + wrong_tries * 20` to `total_penalty_mins`. Post-AC submissions on the same problem are ignored; unsolved problems contribute `0` to `total_penalty_mins`.
  - **First Blood**: earliest `Accepted` `(created_at ASC, id ASC)` per `problem_id` among non-excluded submissions marks `is_first_blood = true`.
  - **Ordering**: `solved_count DESC`, `total_penalty_mins ASC`, `last_ac_at ASC` (`None` / `0` when `solved_count == 0`), `user_id ASC`. Includes all non-excluded `contest_user` participants (even with 0 submissions) plus any non-excluded user with in-window submissions.
- **Admin Statistics (`GET /api/admin/contests/{id}/statistics`)**:
  - Aggregates in-window submissions per contest problem (`display_seq`, `problem_id`, `title`, `submission_count`, `ac_count`, `wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`, `other_count`, `distinct_submitters`) plus contest totals (`registered_count`, `active_submitter_count`, `total_submissions`, `total_ac`).

### D5. Announcements & 1-on-1 Clarification State Machine
- **Announcements (`contest_notification`)**:
  - `title`: trimmed non-empty `<= 255` chars (`VARCHAR(255)`), no NUL; `content`: trimmed non-empty `<= 20_000` bytes, no NUL.
  - Staff (`FullManage | Collaborator`) create/update/delete in a transaction with `operation_log`.
- **Clarifications (`contest_clarification_thread` + `contest_clarification_message`)**:
  - `title`: trimmed non-empty `<= 128` chars (`VARCHAR(128)`), no NUL; `content`: trimmed non-empty `<= 10_000` bytes, no NUL.
  - Participant creation (`POST /api/contests/{id}/clarifications`): requires enrolled participant (`contest_user`) and `running` phase (`< start_time` -> `403 ContestNotStarted`, `>= end_time` -> `403 ContestEnded`); optional `problem_seq` resolved to `contest_problem.problem_id` (`400 ValidationFailed` if invalid); inserts thread (`status = 0`, `admin_unread_count = 1`, `user_unread_count = 0`, `last_replied_by = actor.user_id`) + initial message (`is_from_admin = false`).
  - Thread inspection (`GET /api/contests/{id}/clarifications/{thread_id}`): non-owner non-staff -> `404 ClarificationNotFound`; thread owner clears `user_unread_count = 0`; `FullManage` or `Collaborator` clears `admin_unread_count = 0` (`contest:view:all` observer without `FullManage`/`Collaborator` reads without clearing duty unread count).
  - Posting a reply (`POST /api/contests/{id}/clarifications/{thread_id}/messages`):
    - Rejects `status == 2` (closed) with `400 BadRequest` for everyone (staff may reopen first via status endpoint).
    - Staff (`FullManage | Collaborator`): allowed anytime while open (regardless of `ContestPhase`, including if a contest is rescheduled back to `upcoming`), sets `is_from_admin = true`, `status = 1`, `last_replied_by = actor.user_id`, `last_message_at = NOW()`, `user_unread_count = user_unread_count + 1`, `admin_unread_count = 0`.
    - Thread owner: requires enrolled participant and `running` phase (`>= end_time` -> `403 ContestEnded`), sets `is_from_admin = false`, `status = 0`, `last_replied_by = actor.user_id`, `last_message_at = NOW()`, `admin_unread_count = admin_unread_count + 1`, `user_unread_count = 0`.
  - Staff status update (`PUT /api/admin/contests/{id}/clarifications/{thread_id}/status`): `FullManage | Collaborator` sets `status` in `0..=2` + `operation_log`.

### D6. Endpoint Inventory (26 Operations)
| # | Tier | Method | Path | Guard |
| --- | --- | --- | --- | --- |
| 1 | optional_auth | GET | `/api/contests` | `OptionalUser` (hides `is_visible=false` & uninvited `private`) |
| 2 | optional_auth | GET | `/api/contests/{id}` | `OptionalUser` (`private`/hidden guarded; masks unjoined `protected` description) |
| 3 | optional_auth | GET | `/api/contests/{id}/problems` | End-User Contest Content Guard |
| 4 | optional_auth | GET | `/api/contests/{id}/problems/{seq}` | End-User Contest Content Guard |
| 5 | optional_auth | GET | `/api/contests/{id}/announcements` | End-User Contest Content Guard |
| 6 | optional_auth | GET | `/api/contests/{id}/rank` | End-User Contest Content Guard + `ContestRank` 15s Singleflight |
| 7 | authenticated | POST | `/api/contests/{id}/join` | `CurrentUser` (unended `public` or password-verified `protected`) |
| 8 | authenticated | GET | `/api/contests/{id}/clarifications` | `CurrentUser` (own threads for participant; all threads for staff/`contest:view:all`) |
| 9 | authenticated | POST | `/api/contests/{id}/clarifications` | `CurrentUser` (enrolled participant during `running` phase) |
| 10 | authenticated | GET | `/api/contests/{id}/clarifications/{thread_id}` | `CurrentUser` (owner or staff/`contest:view:all`; clears side unread count) |
| 11 | authenticated | POST | `/api/contests/{id}/clarifications/{thread_id}/messages` | `CurrentUser` (staff anytime when open; owner during `running` when open) |
| 12 | authenticated | GET | `/api/admin/contests` | `contest:view:all` \| `contest:create` \| prefix `contest:update` |
| 13 | authenticated | POST | `/api/admin/contests` | `contest:create` |
| 14 | authenticated | GET | `/api/admin/contests/{id}` | admin-read gate + (`FullManage` \| `Collaborator` \| `contest:view:all`) |
| 15 | authenticated | PUT | `/api/admin/contests/{id}` | prefix `contest:update` + `FullManage` only |
| 16 | authenticated | POST | `/api/admin/contests/users/resolve` | `contest:create` \| prefix `contest:update` |
| 17 | authenticated | GET | `/api/admin/contests/{id}/participants` | admin-read gate + (`FullManage` \| `Collaborator` \| `contest:view:all`) |
| 18 | authenticated | POST | `/api/admin/contests/{id}/participants` | prefix `contest:update` + (`FullManage` \| `Collaborator`) |
| 19 | authenticated | DELETE | `/api/admin/contests/{id}/participants/{user_id}` | prefix `contest:update` + (`FullManage` \| `Collaborator`) |
| 20 | authenticated | PUT | `/api/admin/contests/{id}/collaborators` | prefix `contest:update` + `FullManage` only |
| 21 | authenticated | POST | `/api/admin/contests/{id}/announcements` | prefix `contest:update` + (`FullManage` \| `Collaborator`) |
| 22 | authenticated | PUT | `/api/admin/contests/{id}/announcements/{announcement_id}` | prefix `contest:update` + (`FullManage` \| `Collaborator`) |
| 23 | authenticated | DELETE | `/api/admin/contests/{id}/announcements/{announcement_id}` | prefix `contest:update` + (`FullManage` \| `Collaborator`) |
| 24 | authenticated | PUT | `/api/admin/contests/{id}/clarifications/{thread_id}/status` | prefix `contest:update` + (`FullManage` \| `Collaborator`) |
| 25 | authenticated | GET | `/api/admin/contests/{id}/statistics` | admin-read gate + (`FullManage` \| `Collaborator` \| `contest:view:all`) |
| 26 | authenticated_uploads | POST | `/api/admin/uploads/contest` | `contest:create` OR prefix `contest:update` |

## 3. Pre-Agreed Testing Seams (Option A Layout)

- **Inline unit tests (<= 150 lines)**:
  - `rhenium-core/src/error.rs`: status mappings for `ContestAccessDenied` (403), `ContestNotificationNotFound` (404), `ClarificationNotFound` (404).
  - `rhenium-infra/src/cache/keys.rs`: verify `RedisKey::ContestRank(_)` resolves to `15s` fixed TTL.
- **Black-box & pure-engine tests (`backend/crates/rhenium-contest/tests/contest_core.rs`)**:
  - Pure `ContestPhase` & End-User Contest Content Guard decision matrix (`public` upcoming/running/ended anonymous vs joined, `protected` & `private` pre/post-end enforcement, hidden contest 404 vs staff preview, `FullManage` vs `Collaborator` permission matrix).
  - Contest create/update validation (`title <= 128`, `start_time < end_time`, `protected` password rules, `display_seq` `0..N-1` contiguity, override limit bounds, language intersection helper).
  - Pure `compute_acm_scoreboard` tests: standard ICPC +20m penalty, `CompileError`/`SystemError`/`Cancelled`/`Pending` excluded from wrong tries, unsolved problems add 0 penalty, post-AC submissions ignored, whole-minute floor, tie-breaking, `hide_admin_in_rank` excluding creator/collaborator/`sysadmin` from both ranking and First Blood, 0-submission registered participants included.
  - Real-tempdir contest image upload UUID write & orphan cleanup + offline Axum `oneshot` RBAC/route guard tests on real `rhenium-contest` route factories (including no `DELETE /api/admin/contests/{id}` -> 405).
- **API Assembly & OpenAPI Parity (`backend/apps/rhenium-api/src/router_tests.rs`)**:
  - Mount all 4 real `rhenium-contest` route factories; verify anonymous 401, insufficient-permission 403 (`user` rejected across admin & contest upload routes before DB extraction), `DELETE /api/admin/contests/1` 405 even for `sysadmin`, OpenAPI security parity across all 26 operations, removal of `/api/contest/ping` & `ContestSummaryDto`, 0 dangling `$ref`, and 0 `"Value"` schema.
