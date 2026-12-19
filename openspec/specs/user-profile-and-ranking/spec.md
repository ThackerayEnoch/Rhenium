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
`GET /api/users/rank` MUST run behind the global login wall, paginate users via `PageQuery` ordered deterministically by `(solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC)` excluding disabled accounts, and load default-size (`page_size = 20`) pages through `CacheClient::get_or_load_locked` with a fixed 15-second TTL (non-default `page_size` queries bypass shared caching).

#### Scenario: Paginated global ranking preserves deterministic ordering
- **WHEN** an authenticated caller requests `GET /api/users/rank?page=1&page_size=20`
- **THEN** the response returns ranked public user entries ordered by `solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC` loaded through the distributed lock
- **AND** disabled users are excluded and no private fields (`email`, `student_no`) are returned
