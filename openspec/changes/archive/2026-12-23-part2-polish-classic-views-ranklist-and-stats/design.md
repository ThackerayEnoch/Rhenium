# Design: Part 2 — Classic UX Polish, PrimeVue 4 Ranklist Redesign, Progress Tracking & 30s Cached Statistics

## 1. Testcase Progress Tracking (`completed_cases`, Item 8 / Q6a)

### 1.1 Judger & Internal Protocol (`rhenium-core`, `rhenium-judger`)
- `rhenium-core/src/judge.rs` (`InternalJudgeResult`): add `#[serde(default)] pub completed_cases: Option<i32>`. Rolling-upgrade compatible: older judgers omit the field (`None`), newer judgers emit it.
- `rhenium-judger/src/executor/{dispatch.rs, cases.rs, mod.rs}`:
  - `Started(Compiling)`: `completed_cases: Some(0)`, `passed_cases: Some(0)`, `total_cases: Some(task.cases.len() as i32)`.
  - `Started(Judging)`: `completed_cases: Some(0)`, `passed_cases: Some(0)`, `total_cases: Some(task.cases.len() as i32)`.
  - `Progress(Judging, cases)` (throttled `>= 500ms` across both `fail_fast` and `all_cases`): `completed_cases: Some(cases.len() as i32)`, `passed_cases: Some(ac_count)`, `total_cases: Some(task.cases.len() as i32)`.
  - `Finished(status, cases)`: `completed_cases: Some(cases.len() as i32)`, `passed_cases: Some(ac_count)`, `total_cases: Some(task.cases.len() as i32)`.
  - Invariants: `0 <= passed_cases <= completed_cases <= total_cases`.

### 1.2 Redis `JudgeStatusCache` & Monotonic `LUA_STATUS_CAS` (`rhenium-infra`, `rhenium-submission`)
- **Rollout Boundary (API-First)**: Upgrade and drain all old API / submission-consumer instances **before** enabling new `rhenium-judger` instances that emit `completed_cases`. This prevents old consumers running the legacy `LUA_STATUS_CAS` from overwriting `completed_cases` in Redis. Once all consumers run the new Lua CAS, mixed legacy/new judger payloads during Judger rollout are handled monotonically without UI regression.
- `rhenium-infra/src/cache/client.rs` (`JudgeStatusCache`):
  - Add `#[serde(default)] pub completed_cases: Option<i32>`.
  - `validate()` enforces: `completed_cases >= 0`, `completed_cases <= total_cases` (when both present), and `passed_cases <= completed_cases` (when both present), in addition to existing bounds.
  - **`LUA_STATUS_CAS` & Rust `merge_update`/`accepts_update` parity** when `incoming.submission_judge_version == current.submission_judge_version` and `incoming.status == 7 && current.status == 7`:
    - Normalize Lua `nil` and `cjson.null` as absent (`None`), and define the observable executed-case lower bound `cur_lb = current.completed_cases ?? current.passed_cases`.
    - **Rule 1 (no `passed_cases` regression)**: if `current.passed_cases` is present and (`incoming.passed_cases` is absent or `incoming.passed_cases < current.passed_cases`), reject (`0`).
    - **Rule 2 (observable lower-bound monotonicity & no erasure of known `completed_cases`)**:
      - When `incoming.completed_cases` (`inc_c`) is present:
        - If `cur_lb` is absent: accept and store `ARGV[1]` verbatim.
        - If `inc_c < cur_lb`: reject (`0`) — prevents a late new payload `(0, 0, 5)` from regressing a legacy `(nil, 3, 5)` entry whose UI displays `3 / 5`.
        - If `inc_c > cur_lb`: accept and store `ARGV[1]` verbatim — advances non-AC `all_cases` progress (`0 -> 1 -> 2`) and upgrades legacy `(nil, 3)` to `(4, 3)`.
        - If `inc_c == cur_lb`: if `current.completed_cases` is absent, accept (equal-value upgrade `(nil, 3) -> (3, 3)` adds explicit `completed_cases` without regressing display); otherwise accept only if `incoming.passed_cases > current.passed_cases` (rejecting duplicates like `(2, 1) -> (2, 1)`).
      - When `incoming.completed_cases` is absent (legacy judger payload):
        - Require `incoming.passed_cases` (`inc_p`) to be present (otherwise reject).
        - If `current.completed_cases` is absent: accept iff `current.passed_cases` is absent or `inc_p > current.passed_cases` (store `ARGV[1]` verbatim).
        - If `current.completed_cases` (`cur_c`) is present: accept **only** when `inc_p > cur_c`, and store the merged JSON with `completed_cases = inc_p` (re-encoded from the flat scalar `JudgeStatusCache` table) so `(2, 1, 5)` receiving legacy `(nil, 3, 5)` advances cleanly to `(3, 3, 5)` without erasing `completed_cases`; reject when `inc_p <= cur_c`.
    - Higher `submission_judge_version` always resets and accepts; within the same version, terminal states (`rank = 4`) always override intermediate states (`rank < 4`) and cannot be overwritten by `Judging`.
- `rhenium-submission`:
  - `submit/service.rs` (`pending_status`, also reused by batch `rejudge/service.rs`): initialize `Pending` cache entries uniformly with `completed_cases: Some(0), passed_cases: Some(0), total_cases: Some(case_count)` (matching existing `passed_cases: Some(0)` and `total_cases: Some(case_count)`).
  - `consumer/handler.rs`: propagate `completed_cases` from `InternalJudgeResult` (on `Finished`, fallback `result.completed_cases.or_else(|| (!result.cases.is_empty()).then_some(result.cases.len() as i32))`); do **NOT** weaken existing PG `status <= $3` CAS guard.
  - `query/dto.rs` & `query/detail.rs`: add `pub completed_cases: Option<i32>` to `SubmissionStatusDto`, populated from `JudgeStatusCache` on cache hit (zero extra DB queries); on Redis cache miss (PG fallback), return `completed_cases: None` without fabricating a count; on legacy Redis cache hit lacking `completed_cases`, deserialize `completed_cases: None` and pass through `passed_cases`/`total_cases` for UI fallback.

---

## 2. Global Ranklist Privacy & Redesign (Item 9)

- **Backend (`rhenium-user/src/profile/{dto.rs, mod.rs}`)**:
  - Remove `pub roles: Vec<RoleBadgeDto>` from `UserRankItemDto`.
  - Remove `load_role_badges` query from `load_rank_page` (`GET /api/users/rank`). `GET /api/users/{id}` public profile remains untouched.
  - Bump `UserRankPage` cache tag suffix from `e0` to `v2_e0` so new API instances immediately bypass pre-upgrade 15s Redis payloads containing `"roles"`.
  - **Rollout Cutover**: Complete removal of `roles` from user-facing `/api/users/rank` responses takes effect once old API instances (and pre-upgrade frontend bundles reading `row.roles`) stop receiving traffic; during mixed rollout, `v2_e0` prevents old cached payloads from leaking into upgraded API instances.
- **Frontend (`frontend/src/themes/classic/pages/portal/RankingPage.vue`, `features/portal/ranking.ts`)**:
  - Replace the bare HTML `<table>` with PrimeVue 4 (`DataTable`, `Column`, `Avatar`, `Tag`, `ProgressBar`, `Paginator`, `Skeleton`) + `PrimeIcons` + TailwindCSS styled cleanly in the Classic theme (`bg-white dark:bg-gray-800`, crisp top summary header, medal-styled top-3 rank `<Tag>`s, user `<Avatar>` + nickname/username link to public profile, solved/submission counts, readable AC-rate `<ProgressBar>`, last solved timestamp, PrimeVue `<Paginator>` synced with `?page=`).
  - Add a monotonic `requestSeq` guard in `useRanking()` (`frontend/src/features/portal/ranking.ts`) covering success, error, `router.replace`, and `finally` (`loading`) so slow out-of-order responses from earlier pages never overwrite a newer page's URL, rows, loading state, or error state/toast.
  - Strictly zero `角色` column, zero admin/staff badges, and zero bare text placed directly on a plain card.

---

## 3. Problem Detail Metadata, Creator Identity, Status Display ID & Navbar (Items 5, 6, 7, 10)

### 3.1 Backend DTOs & Rolling-Upgrade Cache Safety
- **Problem Detail (`rhenium-problem/src/problem/{dto.rs, catalog.rs}`)**:
  - Add `pub creator_username: Option<String>` and `pub creator_nickname: Option<String>` to `ProblemDetailDto`.
  - Add `created_by: UserId` to `StaticProblemRow`, bump static cache tag prefix from `prob_st:{id}:` to `prob_st_v2:{id}:` (rolling-upgrade safe), and fetch fresh `u.username` / `u.nickname` via `LEFT JOIN user_account u ON u.id = $3` inside `merge_detail`'s existing single PG query (zero extra DB roundtrips, always fresh after nickname edits, graceful `None` if creator account is missing).
- **Contest Problem Detail (`rhenium-contest/src/problem/{dto.rs, service.rs}`)**:
  - Add `pub judge_mode: String`, `pub creator_username: Option<String>`, and `pub creator_nickname: Option<String>` to `ContestProblemDetailDto`.
  - Add `judge_mode: String` and `created_by: UserId` to `DetailRow`, bump static cache tag prefix from `c_pdet:{id}:{seq}:` to `c_pdet_v2:{id}:{seq}:`, and load fresh `(username, nickname)` from `user_account WHERE id = $1` (`fetch_optional`, graceful `None` when missing) outside the 900s static cache.
- **Submission List (`rhenium-submission/src/query/{dto.rs, list.rs, detail.rs}`)**:
  - Add `pub problem_display_id: Option<String>` to `SubmissionListItemDto`, populated from `p.display_id` via the existing `JOIN problem p ON p.id = s.problem_id` (zero extra joins).

### 3.2 Classic Frontend Rendering
- **Item 5 (`AppTopBar.vue`)**: Move `{ label: '排行榜', icon: 'pi pi-chart-bar', name: 'ranking', root: true, route: '/ranking' }` directly after `反馈` (`issues`) and before `管理` (`admin` / reserved spacer).
- **Item 6 (`ProblemStatement.vue`)**:
  - Remove `<Tag ...>测试点模式: ...</Tag>`.
  - Enforce exact tag order preserving existing severity colors:
    1. `题目ID` (`severity="info"`)
    2. `时间限制` (`severity="success"`)
    3. `空间限制` (`severity="danger"`)
    4. `判题模式` (`severity="info"`, rendered whenever `problem.judge_mode` is non-empty, now present on both practice and contest problems)
    5. `类型: ACM` (`severity="danger"`)
    (Optional contest `栈限制` stays after `类型: ACM` only when `contestId !== undefined && problem.stack_limit_mb != null`.)
- **Item 7 (`ProblemStatement.vue`)**: Always render `出题人` in the top-right stats card for both practice and contest problems using `problem.creator_nickname?.trim() || problem.creator_username?.trim() || '—'`.
- **Item 8 (`workspace.ts`, `ProblemSubmission.vue`)**: Widen `Draft['result']` to include `completed_cases`, `passed_cases`, and `total_cases`. While `isJudging(status)` (when `completed_cases != null || passed_cases != null`), show `已运行 {{ completed_cases ?? passed_cases }} / {{ total_cases }} 个测试点` (or `已运行 {{ completed_cases ?? passed_cases }} 个测试点` if `total_cases == null`).
- **Item 10 (`StatusIndex.vue`)**: Render the problem column link/text as `${prefix} ${row.problem_title}` (single space): for contest context (`contestId !== undefined && contestSequence.has(row.problem_id)`), `prefix = sequenceLabel(contestSequence.get(row.problem_id))`; otherwise `prefix = row.problem_display_id?.trim() || String(row.problem_id)`.

---

## 4. 30s Distributed-Lock Cached Statistics APIs & Polling UI (Items 11 & 12)

### 4.1 `GET /api/problems/{id}/statistics` (Item 11)
- **Route & Security**: Mount in `rhenium-problem/src/problem/mod.rs` and `rhenium-api/src/openapi.rs` under `authenticated` tier (`bearer_auth` / `cookie_auth`). Anonymous callers fail with `401 AuthUnauthorized` before reaching the handler.
- **Authorization (Explicit `Some`/`None` Handling — Fail Closed)**:
  - Call `service::cached_view(Some(&actor), id)` first:
    - `Err(err)` → return immediately (`404 ProblemNotFound` / `403 ProblemHidden`), never touching shared cache.
    - `Ok(Some(_))` → `AuthzContext` already executed the authoritative PG visibility + `perm::PROBLEM_VIEW_ALL` check (`Some(true)` = privileged viewer, `Some(false)` = standard user who passed `visibility == 1`); proceed to shared cache.
    - `Ok(None)` → `AuthzContext` was absent or non-authoritative. **Do NOT treat `Ok(None)` as authorized.** Before touching shared cache, run an explicit authoritative PG check (`SELECT visibility FROM problem WHERE id = $1` on `pool`):
      - `None` → return `404 ErrorCode::ProblemNotFound` (never poison shared negative cache).
      - `Some(visibility)` → check `PolicyGuard::has_permission(Some(&actor), perm::PROBLEM_VIEW_ALL)`; if `visibility != 1 && !can_see_all`, return `403 ErrorCode::ProblemHidden` immediately before reading or writing shared cache.
  - Because every request checks authoritative PG visibility (via `AuthzContext` or the `None` fallback) before reading `prob_stat_{id}_e0`, a problem transitioning from public (`1`) to hidden (`2`) is immediately denied (`403`) to standard users even while the 30s stats cache is still hot, and an admin warming a hidden problem's cache cannot expose it to standard users on either path.
- **Distributed-Lock Cache**:
  - Add `SharedCacheFamily::ProblemStatistics` (`tag_prefix = "prob_stat"`) in `rhenium-infra/src/cache/keys.rs` (update `SharedCacheFamily::ALL` count accordingly).
  - Load `ProblemStatisticsDto { problem_id, submission_count, ac_count, wa_count, tle_count, mle_count, re_count, ce_count }` via `cache.get_or_load_locked` (`CacheLoadSpec::new(&format!("{prefix}_{id}_e0"), "e0", 30_000, (ErrorCode::ProblemNotFound, "题目不存在"), cache.cache_config())`).
  - SQL: `SELECT p.id AS problem_id, COALESCE(s.submission_count,0) ..., ... FROM problem p LEFT JOIN problem_statistics s ON s.problem_id = p.id WHERE p.id = $1` (returns zero counts for a valid problem without a `problem_statistics` row; returns `None` → `404` only if `problem` is missing).

### 4.2 `GET /api/contests/{id}/problems/statistics` (Item 12)
- **Route & Security**: Mount in `rhenium-contest/src/problem/mod.rs` and `rhenium-api/src/openapi.rs` under `authenticated` tier (`bearer_auth` / `cookie_auth`).
- **Authorization**: Enforce the exact same participant content guard as `GET /api/contests/{id}/problems`: `read_access(pool, id, actor, ContestPolicy::ContentRead)` + `access.content(actor, UtcDateTime::now())` BEFORE touching shared cache (blocks hidden/unjoined/upcoming non-staff callers without poisoning cache).
- **Distributed-Lock Cache**:
  - Add `SharedCacheFamily::ContestProblemStatistics` (`tag_prefix = "c_pstat"`) in `rhenium-infra/src/cache/keys.rs`.
  - Load `Vec<ContestProblemStatisticsItemDto>` (`{ problem_id, display_seq, title, submission_count, ac_count, wa_count, tle_count, mle_count, re_count, ce_count }`) via `cache.get_or_load_versioned(pool, &[("contest_meta", id.get()), ("contest_problem_proj", id.get())], &format!("{prefix}:{id}:"), 30_000, (ErrorCode::ContestNotFound, "竞赛不存在"), ...)` (uses Redis distributed lock + in-process singleflight with 30s TTL AND epoch-matched `REPEATABLE READ READ ONLY` snapshot).
  - Inside loader snapshot: read `(start_time, end_time)` from `contest WHERE id = $1` (returning `Ok(None)` if missing), then aggregate `contest_problem cp JOIN problem p` `LEFT JOIN submission s ON s.contest_id = $1 AND s.problem_id = cp.problem_id AND s.created_at BETWEEN start_time AND end_time` ordered by `cp.display_seq` (using exact verdict mapping `0=AC, -1=WA, 1=TLE, 2=MLE, 3=RE, -2=CE`).

### 4.3 Frontend 30s Polling, Stale-Response Guard & Close Toggle
- **Problem Detail (`ProblemStatement.vue`, Item 11)**:
  - Add `max-h-[calc(100vh-5.5rem)] overflow-y-auto` on the right sidebar (`w-[25%]`) so cards remain reachable on shorter viewports.
  - Below the tags card (rendered even when `problem.tags` is empty), copy the 6-verdict (`AC/WA/TLE/MLE/RE/CE`) `ProgressBar` markup/styles from `ProblemsPage.vue`, **omitting the problem title**, and add a header toggle button (`关闭` / `隐藏统计` when visible; compact `显示提交统计` button when closed).
  - Polling lifecycle: when open, fetch immediately (or initialize from `problem` counts + schedule `setInterval(..., 30_000)`) via `GET /api/problems/{id}/statistics` (or `GET /api/contests/{contestId}/problems/statistics` matching `problem.id` when `contestId !== undefined`); discard stale out-of-order responses using monotonic request sequence + active problem/contest ID check; stop polling immediately when closed, switching problems, or unmounting; suppress repetitive background polling error toasts (avoid spamming a toast every 30s when offline!).
- **Contest Problem List (`homeworkDetail.vue` + `ProblemsComponent.vue`, Item 12)**:
  - In `homeworkDetail.vue`'s left sidebar (`w-[25%]`), directly below the contest info card (`比赛编号 / 作者 / 总题目数`), render the titled 6-verdict stats card (`v-if="selectedTab === 'problems'"`), using the same 6-bar visual style as `ProblemsPage.vue` with title `${sequenceLabel(active.display_seq)}. ${active.title}`.
  - Hovering or clicking a problem row in `ProblemsComponent.vue` updates the active selected problem (defaulting to the first lineup problem when loaded; resetting cleanly on `contestId` change).
  - Polling lifecycle: start `GET /api/contests/{id}/problems/statistics` fetch + `30_000ms` interval ONLY while `selectedTab === 'problems'`; stop & clear interval immediately when switching to any other tab or unmounting; discard stale responses via sequence + `contestId` guard.
