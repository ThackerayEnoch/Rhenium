# Tasks: Part 2 — Classic UX Polish, PrimeVue 4 Ranklist Redesign, Progress Tracking & 30s Cached Statistics

## Block 2A: Backend APIs, Judger Progress (`completed_cases`), 30s Distributed-Lock Caches & Contract Sync (Items 6–12)

- [x] **2.1 Add backward-compatible `completed_cases` across Judger, Redis CAS, and Submission Status API (Item 8 / Q6a)**
  - `backend/crates/rhenium-core/src/judge.rs`: add `#[serde(default)] pub completed_cases: Option<i32>` to `InternalJudgeResult`.
  - `backend/apps/rhenium-judger/src/executor/{dispatch.rs, cases.rs, mod.rs}`: populate `completed_cases: Some(cases.len() as i32)` on `Started` (`0`), `Progress`, and `Finished` (preserving `passed_cases` and `total_cases`).
  - `backend/crates/rhenium-infra/src/cache/client.rs`: add `#[serde(default)] pub completed_cases: Option<i32>` to `JudgeStatusCache`, extend `validate()` (`0 <= passed_cases <= completed_cases <= total_cases`), update `LUA_STATUS_CAS` and Rust `merge_update`/`accepts_update` with observable lower-bound monotonicity (`cur_lb = current.completed_cases ?? current.passed_cases`), non-regression of `passed_cases`, equal-value upgrade when `current.completed_cases` is absent, and legacy-to-new merge (`completed_cases = inc_p` when `inc_c` is absent and `inc_p > cur_c`) without erasing known `completed_cases`.
  - `backend/crates/rhenium-submission/src/{consumer/handler.rs, submit/service.rs, rejudge/service.rs, query/{dto.rs, detail.rs}}`: initialize `Pending` cache entries uniformly to `completed_cases: Some(0), passed_cases: Some(0), total_cases: Some(case_count)` for both normal submit and batch rejudge (`pending_status`); propagate `completed_cases` through consumer without weakening PG `status <= $3` CAS; expose `completed_cases: Option<i32>` on `SubmissionStatusDto` from Redis hit (returning `None` without fabricating on cache miss, and deserializing `None` on legacy cached JSON).
  - Tests:
    - Shared test table executed against BOTH Rust `merge_update`/`accepts_update` AND real-Redis `LUA_STATUS_CAS` covering: missing `completed_cases` field, JSON `"completed_cases": null`, legacy `(nil, 3, 5)` rejecting late new `(0, 0, 5)` and `(2, 2, 5)`, equal-value upgrade `(nil, 3, 5) -> (3, 3, 5)`, current `(2, 1, 5)` receiving legacy `(nil, 3, 5)` merging to `(3, 3, 5)` and rejecting `(nil, 2, 5)`, non-AC `all_cases` progression `(0, 0, 5) -> (1, 0, 5) -> (2, 0, 5)`, duplicates rejected, new `submission_judge_version` reset, and terminal state override.
    - Submission status tests covering `Pending` cache hit (`completed_cases = Some(0), passed_cases = Some(0), total_cases = Some(N)` for both submit & rejudge), Redis cache miss (`completed_cases = None`, not fabricated), legacy Redis payload fallback (`completed_cases = None, passed_cases = Some(3)`), and at least one end-to-end real-Redis → `GET /api/submissions/{id}/status` sequence verifying non-regression for mixed legacy/new messages.
    - `rhenium-judger` `fail_fast`/`all_cases` `completed_cases` emission and `InternalJudgeResult` legacy JSON deserialize tests.

- [x] **2.2 Remove `roles` from Global Ranklist API, expose `problem_display_id` on Submission List, and expose `creator_*` / `judge_mode` on Problem & Contest Details (Items 6, 7, 9, 10)**
  - `backend/crates/rhenium-user/src/profile/{dto.rs, mod.rs}`: remove `roles` from `UserRankItemDto`, drop `load_role_badges` from `load_rank_page`, bump `UserRankPage` cache tag suffix (`e0` → `v2_e0`); leave `GET /api/users/{id}` public profile untouched.
  - `backend/crates/rhenium-submission/src/query/{dto.rs, list.rs, detail.rs}`: add `problem_display_id: Option<String>` to `SubmissionListItemDto` sourced from existing `problem` join.
  - `backend/crates/rhenium-problem/src/problem/{dto.rs, catalog.rs}`: add `creator_username: Option<String>` and `creator_nickname: Option<String>` to `ProblemDetailDto`; store `created_by` in `StaticProblemRow` with bumped static cache prefix `prob_st_v2:{id}:` and fetch fresh creator names via `LEFT JOIN user_account` inside `merge_detail`'s existing PG query.
  - `backend/crates/rhenium-contest/src/problem/{dto.rs, service.rs}`: add `judge_mode: String`, `creator_username: Option<String>`, and `creator_nickname: Option<String>` to `ContestProblemDetailDto`; bump static cache prefix `c_pdet_v2:{id}:{seq}:` and fetch fresh creator names from `user_account` outside the 900s static cache.
  - Tests: verify `GET /api/users/rank` omits `roles` & `is_admin` on BOTH default pagination (`page=1&page_size=20`, after pre-warming legacy `user_rank_page_1_e0` cache with `"roles"`) AND non-default pagination (`page=1&page_size=10`), while `GET /api/users/{id}` remains intact; verify `GET /api/submissions` returns `problem_display_id`; verify problem/contest details return `creator_*` & `judge_mode` (including missing creator row yielding `None` rather than 500).

- [x] **2.3 Add 30s distributed-lock cached `GET /api/problems/{id}/statistics` and `GET /api/contests/{id}/problems/statistics` and sync OpenAPI/TS contracts (Items 11, 12)**
  - `backend/crates/rhenium-infra/src/cache/keys.rs`: add `SharedCacheFamily::ProblemStatistics` (`"prob_stat"`) and `SharedCacheFamily::ContestProblemStatistics` (`"c_pstat"`), updating `SharedCacheFamily::ALL`.
  - `backend/crates/rhenium-problem/src/problem/{mod.rs, dto.rs, catalog.rs, service.rs}`: add `ProblemStatisticsDto` and `GET /api/problems/{id}/statistics`, handling BOTH `Ok(Some(_))` and `Ok(None)` from `service::cached_view` (running authoritative PG `visibility` + `perm::PROBLEM_VIEW_ALL` check on `None` fallback, fail-closed, never writing 403/404 to shared cache) BEFORE calling `cache.get_or_load_locked` with 30s TTL; zero counts if `problem_statistics` row missing, `404` if problem missing, `403 ProblemHidden` if non-public without `problem:view:all`.
  - `backend/crates/rhenium-contest/src/problem/{mod.rs, dto.rs, service.rs}`: add `ContestProblemStatisticsItemDto` and `GET /api/contests/{id}/problems/statistics` (checking `read_access(ContestPolicy::ContentRead)` + `access.content` before `cache.get_or_load_versioned` on `["contest_meta", "contest_problem_proj"]` with 30s TTL, aggregating in-window 6-verdict counts ordered by `display_seq`).
  - `backend/apps/rhenium-api/src/openapi.rs`: register both new paths and DTO schemas in `authenticated` tier with `bearer_auth` and `cookie_auth`.
  - Run `make sync-contracts` and `make verify-contracts` so `contracts/openapi.json`, `contracts/ts/`, and `frontend/src/api/generated/schema.d.ts` match.
  - Tests: route/authorization/cache tests verifying:
    - Admin warms hidden problem statistics, then standard user gets `403 ProblemHidden` on BOTH normal `AuthzContext` path and explicit `Ok(None)` fallback path (without poisoning shared cache).
    - Public problem returns `200` to standard user (warming 30s cache), then after toggling problem to hidden (`visibility = 2`), standard user immediately gets `403 ProblemHidden` despite the hot 30s cache while admin still gets `200`.
    - Public problem with no `problem_statistics` row returns `200` zero counts; missing problem returns `404`; anonymous request returns `401`.
    - Contest statistics enforces participant access (`401`/`403`/`404`), 30s versioned locked cache, in-window aggregation, and OpenAPI security metadata parity.

## Block 2B: Classic Navigation, Problem Detail, Judge Dialog Progress, PrimeVue 4 Ranklist, Status Display ID & Contest Stats (Items 5–12)

- [x] **2.4 Update Classic Navbar, Problem Detail (Tags, Author, Closable 30s Stats), Judge Dialog Progress & Status Display ID (Items 5, 6, 7, 8, 10, 11)**
  - `frontend/src/themes/classic/layout/AppTopBar.vue`: move `排行榜` (`icon: 'pi pi-chart-bar'`) after `反馈` and before `管理`.
  - `frontend/src/themes/classic/pages/problems/ProblemStatement.vue`, `ProblemPage.vue`, `ContestProblemPage.vue`, `frontend/src/features/problems/{api.ts, detail.ts}`:
    - Remove `测试点模式` tag; render tags in exact order `题目ID / 时间限制 / 空间限制 / 判题模式 / 类型: ACM` preserving colors (contest optional `栈限制` after `类型: ACM`).
    - Show `出题人` (`creator_nickname || creator_username || '—'`) in top-right stats card for both practice and contest problems.
    - Make right sidebar scrollable (`max-h-[calc(100vh-5.5rem)] overflow-y-auto`), copy the 6-verdict progress bar card from `ProblemsPage.vue` below tags **without the problem title**, add close/reopen toggle, and poll every 30s while open (`GET /api/problems/{id}/statistics` for practice, `GET /api/contests/{contestId}/problems/statistics` for contest) with stale-response guard and clean timer teardown (no toast spam on silent background poll failures).
  - `frontend/src/features/submissions/workspace.ts` & `frontend/src/themes/classic/pages/problems/ProblemSubmission.vue`: preserve `completed_cases`, `passed_cases`, `total_cases` in `Draft['result']` and display live testcase progress (`已运行 X / Y 个测试点`) in the judge result dialog.
  - `frontend/src/themes/classic/pages/submissions/StatusIndex.vue`: render problem cell in one column as `<displayId> <title>` separated by a single space (`P1000 Hello World`; contest sequence prefix inside contest tab).

- [x] **2.5 Redesign Classic Ranklist with PrimeVue 4 & Add Contest Problem List 30s Titled Statistics (Items 9, 12)**
  - `frontend/src/themes/classic/pages/portal/RankingPage.vue` & `frontend/src/features/portal/ranking.ts`: rebuild global Ranklist with PrimeVue 4 (`DataTable`, `Avatar`, `Tag`, `ProgressBar`, `Paginator`, `Skeleton`), PrimeIcons, and TailwindCSS matching Classic theme, removing all role/admin columns and badges, and adding a monotonic `requestSeq` guard to `loadRanking()` across success, error, `router.replace`, and `finally`.
  - `frontend/src/themes/classic/pages/contests/{homeworkDetail.vue, ProblemsComponent.vue}` & `frontend/src/features/contests/api.ts`: render titled 6-verdict submission statistics card directly below the left contest info card (`比赛编号/作者/总题目数`) ONLY when `selectedTab === 'problems'`, synced with hovered/selected row in `ProblemsComponent.vue` (defaulting to first problem, resetting on contest change), polling `GET /api/contests/{id}/problems/statistics` every 30s only while on `problems` tab with stale-response guard and unmount/tab-switch cleanup.
  - Vitest unit/component tests covering:
    - `AppTopBar` menu order (`反馈` → `排行榜` → `管理`).
    - `ProblemStatement` tag order (no testcase mode), `出题人` display, closable 30s stats polling (no title, pause on close, resume on open, cleanup on unmount/problem switch, stale response discard).
    - `ProblemSubmission` dialog showing `completed_cases / total_cases` (and fallback to `passed_cases`, plus non-regression across sequential status payloads from legacy fallback to explicit `completed_cases`).
    - `RankingPage` & `useRanking` PrimeVue 4 rendering, pagination, complete absence of admin/role badges, and out-of-order pagination guard (page 2 resolving/rejecting slower than page 3 leaves URL, rows, `loading`, and `failed` error state belonging to page 3).
    - `StatusIndex` single-column `<displayId> <title>` formatting.
    - `homeworkDetail` + `ProblemsComponent` contest stats visibility strictly on `problems` tab, row-hover/select switching, 30s polling start/stop on tab switch, and stale response discard.

## Verification Plan & Known Baseline Debt

- **OpenSpec Gate**: `make openspec-check`
- **Block 2A Gates**:
  - `make fmt-check` & `git diff --check`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`
  - `cargo test --manifest-path backend/Cargo.toml --workspace --locked`
  - `make verify-contracts` (after `make sync-contracts`)
  - Live Redis/PG test (or isolated integration test) for `LUA_STATUS_CAS` `(completed_cases, passed_cases)` and 30s locked statistics endpoints where infra is reachable
- **Block 2B Gates**:
  - `git diff --check`
  - `cd frontend && pnpm run check`
  - `cd frontend && pnpm exec tsc --noEmit`
  - `cd frontend && pnpm run test <targeted test files>` and full `cd frontend && pnpm run test`
  - `cd frontend && pnpm run build`
- **Known Baseline Debt**:
  - `frontend/src/app/App.test.ts:128,152`: 2 pre-existing Vitest failures (report honestly, never misclassify as full green).
  - Playwright / Chrome E2E: 27 pre-existing baseline failures (out of Block 2B gate).
