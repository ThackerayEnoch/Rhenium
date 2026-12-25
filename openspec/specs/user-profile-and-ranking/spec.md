# user-profile-and-ranking Specification

## Purpose

Define Rhenium's privacy-safe public user profile view and site-wide solved-problem ranking backed by `user_statistics` and bounded Redis caching.

## Requirements

### Requirement: Public user profile returns strictly sanitized public data without cache IDOR
`GET /api/users/{id}` MUST run in `authenticated`, return display data (`id`, `username`, `nickname`, `email`, `avatar_url`, `profile`, roles, stats, `created_at`) via shared `user_profile_v2_{id}` tag (`user_create`/`user_profile` epochs), exclude `student_no`/`is_disabled`/`expire_at`/`password_hash`/`password_initialized`, and return 404 if missing. `/users/{id}` MUST show 5 fields and inline own edit/Security tab.

#### Scenario: Viewing another user's public profile never leaks private fields
- **WHEN** an authenticated caller requests `GET /api/users/{id}` for an existing user (including after a pre-v2 cache entry existed or after an RBAC role update bumped `user_profile` epoch)
- **THEN** the response contains `id`, `username`, `nickname`, `email`, `avatar_url`, public `profile`, role badges, stats, and `created_at` loaded under the `user_profile_v2_{id}` distributed-lock cache key (`user_create` and `user_profile` epochs), with old-epoch `v2` entries evicted on role updates
- **AND** `student_no`, `is_disabled`, `expire_at`, `password_hash`, and `password_initialized` are absent from both the HTTP response and cached `UserProfile` payload

#### Scenario: Own profile switches to inline Security tab without leaving the profile page
- **WHEN** an authenticated user clicks「安全设置」in the topbar account menu or selects the Security tab on `/users/{id}`
- **THEN** the view stays on `/users/{id}?tab=security` and renders the inline password change form inside the tab while preserving Basic Info editing and avatar controls on the first tab

#### Scenario: Requesting a non-existent user profile
- **WHEN** an authenticated caller requests `GET /api/users/{id}` for an ID that does not exist
- **THEN** the API returns HTTP 404 with `ErrorCode::UserNotFound`

### Requirement: Global ranking orders users deterministically from user statistics with short-TTL caching
`GET /api/users/rank` MUST run behind the login wall, order enabled users by `(solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC)`, omit both `username` and role/admin indicators (`username` and `roles` absent from `UserRankItemDto`, effective once old API instances drain; `GET /api/users/{id}` and contest ranking unchanged), and cache default `page_size = 20` pages via `CacheClient::get_or_load_locked` (15s TTL, key `v3_e0`).

#### Scenario: Paginated global ranking preserves deterministic ordering
- **WHEN** an authenticated caller requests `GET /api/users/rank` with default (`page=1&page_size=20`, even after legacy `v2_e0` cache was warmed with `username`) or non-default (`page=1&page_size=10`) pagination
- **THEN** the response returns ranked public user entries ordered by `solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC`
- **AND** disabled users are excluded and neither `username`, `email`, `student_no`, nor role/admin fields (`roles`, `is_admin`) appear in the response or cached payload

### Requirement: Classic global ranking view uses PrimeVue 4 components without admin indicators
The Classic global ranking page (`RankingPage.vue`) MUST fill the desktop main container (`w-full`) with a 9:3 primary leaderboard + contextual sidebar layout, present ranked users using PrimeVue 4 components (`DataTable`, `Avatar`, `Tag`, `ProgressBar`, `Paginator`, `Card`), display only `nickname` (never `username`) linked to `/users/{id}`, guard paginated fetches in `useRanking()` against out-of-order responses with a monotonic request sequence, and omit any role column or admin badge.

#### Scenario: Classic ranking page displays styled PrimeVue table and omits admin role badges
- **WHEN** an authenticated user visits `/ranking` and paginates quickly from page 2 to page 3 where page 2 responds slower than page 3
- **THEN** the page renders ranked users inside an expanded PrimeVue `DataTable` with top-rank badges, user avatar + `nickname` links to `/users/{id}`, solved and submission counts, AC-rate progress bars, and PrimeVue pagination synchronized with `?page=`
- **AND** no `username`, role column, admin badge, or bare HTML `<table>` is rendered, and the slower page 2 response or failure is discarded so URL, rows, loading state, and error state remain on page 3
