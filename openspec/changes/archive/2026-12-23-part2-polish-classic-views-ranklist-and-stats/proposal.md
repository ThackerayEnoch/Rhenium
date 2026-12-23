# Proposal: Part 2 — Classic UX Polish, PrimeVue 4 Ranklist Redesign, Progress Tracking & 30s Cached Statistics

## Why

Item #54 Part 2 addresses eight user-facing Classic usability, privacy, and observability gaps (Owner Items 5–12, Q6a):
- Navigation places Ranklist before Submissions/Contests instead of after Issues and before Admin (Item 5).
- Problem detail displays testcase mode, misorders metadata tags, omits author/creator, and lacks a closable 30s submission-statistics panel (Items 6, 7, 11).
- Post-submission judge modal hides testcase progress, and backend `JudgeStatusCache` tracks only `passed_cases`, stalling progress updates on non-AC `all_cases` runs (Item 8, Q6a).
- Global Ranklist (`RankingPage.vue`) uses a bare HTML table and `GET /api/users/rank` exposes admin/role badges (Item 9).
- Submissions list omits `problem_display_id` before the problem title (Item 10).
- Contest problem list lacks a 30s distributed-lock cached per-problem verdict statistics card under contest info (Item 12).

## What Changes

- **Block 2A (Backend APIs, Judger Progress, 30s Distributed-Lock Caches & Contract Sync — Items 6–12)**:
  - Add backward-compatible `completed_cases` (`#[serde(default)]`) across `InternalJudgeResult`, `rhenium-judger` (`Started`/`Progress`/`Finished`), `JudgeStatusCache` + monotonic `LUA_STATUS_CAS`, `rhenium-submission` consumer, and `SubmissionStatusDto`.
  - Remove `roles` from `UserRankItemDto` (`GET /api/users/rank`), drop `load_role_badges`, and bump `UserRankPage` cache key suffix (`v2_e0`) to prevent stale role payloads during rolling upgrade.
  - Add `problem_display_id` to `SubmissionListItemDto`; add `creator_username` & `creator_nickname` to `ProblemDetailDto` and `judge_mode`, `creator_username`, `creator_nickname` to `ContestProblemDetailDto` (bumping static detail cache prefixes `prob_st_v2` / `c_pdet_v2` for rolling-upgrade safety, loading creator names outside 900s static cache).
  - Add `GET /api/problems/{id}/statistics` (`SharedCacheFamily::ProblemStatistics`, 30s TTL via `get_or_load_locked`, visibility-enforced) and `GET /api/contests/{id}/problems/statistics` (`SharedCacheFamily::ContestProblemStatistics`, 30s TTL via `get_or_load_versioned`, contest-access-enforced).
  - Sync OpenAPI (`contracts/openapi.json`), `contracts/ts/`, and `frontend/src/api/generated/schema.d.ts` via `make sync-contracts`.
- **Block 2B (Classic Frontend Views & PrimeVue 4 Ranklist Redesign — Items 5–12)**:
  - Reorder `AppTopBar.vue` navigation so Ranklist sits after Feedback (`反馈`) and before Admin (`管理`) with a PrimeIcon.
  - Update `ProblemStatement.vue`: remove testcase mode badge, enforce exact tag order `题目ID / 时间限制 / 空间限制 / 判题模式 / 类型: ACM` (preserving colors), show `出题人` in top-right stats, and add a closable 30s-polled 6-verdict stats card (without problem title) below tags.
  - Display live testcase progress (`已运行 X / Y 个测试点`) in `ProblemSubmission.vue` judge result dialog.
  - Redesign `RankingPage.vue` with PrimeVue 4 components, PrimeIcons, and TailwindCSS without any admin/role indicators.
  - Prefix problem titles in `StatusIndex.vue` with display ID + space (`P1000 Hello World`).
  - Add the titled 30s-polled 6-verdict stats card in `homeworkDetail.vue` below the left contest info card when on the `problems` tab, synced with `ProblemsComponent.vue` row hover/selection.

## Capabilities

### Modified Capabilities
- `user-profile-and-ranking`: Remove `roles` from `GET /api/users/rank` and specify PrimeVue 4 Ranklist view without admin/role disclosure.
- `problem-catalog`: Expose creator identity on `ProblemDetailDto`, add distributed-lock 30s cached `GET /api/problems/{id}/statistics`, and update Classic navbar/detail tag order, author display, and closable right-sidebar stats.
- `submission-lifecycle`: Expose `completed_cases` on `SubmissionStatusDto` and `problem_display_id` on `SubmissionListItemDto`; update Classic status list format and judge dialog progress.
- `contest-problems-and-collab`: Expose `judge_mode` and creator identity on `ContestProblemDetailDto`, add distributed-lock 30s cached `GET /api/contests/{id}/problems/statistics`, and show titled 30s stats under contest info on the problems tab.
- `judge-cache-queue`: Extend `JudgeStatusCache` and `LUA_STATUS_CAS` with backward-compatible monotonic `completed_cases`.
- `judger-execution`: Emit `completed_cases` alongside `passed_cases` and `total_cases` in `Started`/`Progress`/`Finished` results.

## Impact & Non-Goals

- **In Scope**: Owner Items 5–12 (Item #54 Part 2, Owner Q6a). Zero database schema migrations needed.
- **Out of Scope**: Part 1 (already archived), Part 3 (Items 13–15, 17–18, 25), Part 4 (Items 19–24), modifying `GET /api/users/{id}` public profile `roles`, or changing `judge.result` consumer `Progress` DB `status <= $3` guard.
