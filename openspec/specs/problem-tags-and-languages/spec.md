# problem-tags-and-languages Specification

## Purpose

Define the public read-only language catalog (without exposing server compile commands) and public/administrative tag management APIs.

## Requirements

### Requirement: Public language catalog is read-only, cached, and hides compile commands
`GET /api/languages` MUST be publicly accessible, return enabled languages ordered by `sort_order ASC, id ASC` (seeded with 7 languages: `C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17`, `Rust`, `Go`; `C++ 17` and `C++ 20` enabled for SPJ), cache results under `RedisKey::AllLanguages`, and MUST NEVER expose `compile_command`. No HTTP write endpoints for languages MUST exist.

#### Scenario: Anonymous client lists supported languages
- **WHEN** a client requests `GET /api/languages` on a seeded database
- **THEN** the response returns the 7 enabled languages (`C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17`, `Rust`, `Go`) ordered by `sort_order ASC, id ASC` with `id`, `name`, `description`, `starter_code`, `is_spj`, and `sort_order`
- **AND** `compile_command` is absent from both the response payload and OpenAPI schema

### Requirement: Public tag listing and `tag:manage` admin CRUD keep tag bindings consistent
`GET /api/tags` MUST return enabled tags with optional escaped keyword search. Admin endpoints under `/api/admin/tags` MUST require `tag:manage`, validate non-empty names (`<= 32` chars) and `#RRGGBB` hex colors, map duplicate names to HTTP 409 `ErrorCode::TagAlreadyExists`, map missing IDs to HTTP 404 `ErrorCode::TagNotFound`, clean `problem_tag` and `issue_tag` on deletion, and record `operation_log`.

#### Scenario: Duplicate tag name returns 409 TagAlreadyExists
- **WHEN** an admin with `tag:manage` creates or renames a tag to an existing tag name
- **THEN** the API returns HTTP 409 `ErrorCode::TagAlreadyExists`

#### Scenario: Deleting a tag cleans problem and issue tag associations atomically
- **WHEN** an admin with `tag:manage` calls `DELETE /api/admin/tags/{id}` for an existing tag
- **THEN** associated `problem_tag` and `issue_tag` rows, the `tag` row, and an `operation_log` record are committed in one transaction
