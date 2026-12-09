# User Profile and Ranking Specification

## Purpose

Define Rhenium's privacy-safe public user profile view and site-wide solved-problem ranking backed by `user_statistics` and bounded Redis caching.

## ADDED Requirements

### Requirement: Public user profile returns strictly sanitized public data without cache IDOR
`GET /api/users/{id}` MUST be publicly readable and MUST return only non-sensitive profile data (`id`, `username`, `nickname`, `avatar_url`, public `profile` fields, role badges, and solved/submission statistics with global rank). It MUST NOT expose `email`, `student_no`, `is_disabled`, `expire_at`, `password_hash`, or `password_initialized`, and MUST return HTTP 404 (`ErrorCode::UserNotFound`) for missing user IDs.

#### Scenario: Viewing another user's public profile never leaks private fields
- **WHEN** any anonymous or authenticated caller requests `GET /api/users/{id}` for an existing user
- **THEN** the response contains only public display identity, public profile fields, role badges, and statistics
- **AND** `email`, `student_no`, `is_disabled`, and `expire_at` are completely absent from both the HTTP response and cached `RedisKey::UserProfile(id)` payload

#### Scenario: Requesting a non-existent user profile
- **WHEN** a caller requests `GET /api/users/{id}` for an ID that does not exist
- **THEN** the API returns HTTP 404 with `ErrorCode::UserNotFound`

### Requirement: Global ranking orders users deterministically from user statistics with short-TTL caching
`GET /api/users/rank` MUST paginate users via `PageQuery` ordered deterministically by `(solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC)`, excluding disabled accounts, and cache page payloads under `RedisKey::UserRankPage(page)` using its configured short TTL.

#### Scenario: Paginated global ranking preserves deterministic ordering
- **WHEN** a caller requests `GET /api/users/rank?page=1&page_size=20`
- **THEN** the response returns ranked public user entries ordered by `solved_count DESC, submission_count ASC, last_solved_at ASC NULLS LAST, user_id ASC`
- **AND** disabled users are excluded and no private fields (`email`, `student_no`) are returned
