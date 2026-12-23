# user-profile-and-ranking Specification

## Purpose

Define Rhenium's privacy-safe public user profile view and site-wide solved-problem ranking backed by `user_statistics` and bounded Redis caching.

## Requirements

### Requirement: Public user profile returns strictly sanitized public data without cache IDOR
`GET /api/users/{id}` MUST run behind the global login wall (`authenticated` tier), return only non-sensitive profile data (`id`, `username`, `nickname`, `avatar_url`, public `profile`, role badges, stats with global rank), exclude `email`, `student_no`, `is_disabled`, `expire_at`, `password_hash`, and `password_initialized`, return HTTP 404 (`UserNotFound`) when missing, and load via `CacheClient::get_or_load_locked` keyed by `user_create` and `user_profile` epochs.

#### Scenario: Viewing another user's public profile never leaks private fields
- **WHEN** an authenticated caller requests `GET /api/users/{id}` for an existing user
- **THEN** the response contains only public display identity, public profile fields, role badges, and statistics loaded under the distributed lock
- **AND** `email`, `student_no`, `is_disabled`, and `expire_at` are completely absent from both the HTTP response and cached `UserProfile` payload

#### Scenario: Requesting a non-existent user profile
- **WHEN** an authenticated caller requests `GET /api/users/{id}` for an ID that does not exist
- **THEN** the API returns HTTP 404 with `ErrorCode::UserNotFound`

### Requirement: Global ranking orders users deterministically from user statistics with short-TTL caching
`GET /api/users/rank` MUST run behind the login wall, order enabled users by `(solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC)`, omit role/admin indicators (`roles` removed from `UserRankItemDto`, taking full effect once old API instances drain; `GET /api/users/{id}` unchanged), and cache default `page_size = 20` pages via `CacheClient::get_or_load_locked` (15s TTL, key `v2_e0`).

#### Scenario: Paginated global ranking preserves deterministic ordering
- **WHEN** an authenticated caller requests `GET /api/users/rank` with default (`page=1&page_size=20`, even after legacy `user_rank_page_1_e0` cache was warmed with `roles`) or non-default (`page=1&page_size=10`) pagination
- **THEN** the response returns ranked public user entries ordered by `solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC` (default size loaded through the distributed lock)
- **AND** disabled users are excluded and neither private fields (`email`, `student_no`) nor role/admin fields (`roles`, `is_admin`) appear in the response or cached payload

### Requirement: Classic global ranking view uses PrimeVue 4 components without admin indicators
The Classic global ranking page (`RankingPage.vue`) MUST present ranked users using PrimeVue 4 components (`DataTable`, `Avatar`, `Tag`, `ProgressBar`, `Paginator`), PrimeIcons, and TailwindCSS matching the Classic theme, guard paginated fetches in `useRanking()` against out-of-order responses using a monotonic request sequence, and avoid rendering plain text directly on a bare card or displaying any administrator/role column or badge.

#### Scenario: Classic ranking page displays styled PrimeVue table and omits admin role badges
- **WHEN** an authenticated user visits `/ranking` and paginates quickly from page 2 to page 3 where page 2 responds slower than page 3
- **THEN** the page renders ranked users inside a PrimeVue `DataTable` with top-rank badges, user avatar/profile links, solved and submission counts, AC-rate progress bars, and PrimeVue pagination synchronized with `?page=`
- **AND** no role column, admin badge, or bare HTML `<table>` is rendered, and the slower page 2 response or failure is discarded so URL, rows, loading state, and error state remain on page 3
