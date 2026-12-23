# problem-tags-and-languages Specification

## Purpose

Define the public read-only language catalog (without exposing server compile commands) and public/administrative tag management APIs.

## Requirements

### Requirement: Public language catalog is read-only, cached, and hides compile commands
`GET /api/languages` MUST run in `authenticated`, return the 12 enabled languages ordered by `sort_order ASC, id ASC` (`C 11`→`C++ 11`→`Python 3`→`Java 17`→`Rust`→`Go`→O2/C++17/C++20; 6 C++ SPJ-enabled) via `get_or_load_locked` (`languages_global`), never expose `compile_command`, and expose no HTTP write endpoints. Problem/contest creation MUST default to `C 11` and `C++ 11`.

#### Scenario: Anonymous client lists supported languages
- **WHEN** an unauthenticated client requests `GET /api/languages`
- **THEN** the global login wall rejects the request with HTTP 401 `ErrorCode::AuthUnauthorized`

#### Scenario: Authenticated client lists supported languages
- **WHEN** an authenticated client requests `GET /api/languages` on a seeded or `0012`-migrated database
- **THEN** the response returns the 12 enabled languages in the exact order `C 11`, `C++ 11`, `Python 3`, `Java 17`, `Rust`, `Go`, `C 11 With O2`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2` with `id`, `name`, `description`, `starter_code`, `is_spj`, and `sort_order` via the `languages_global` distributed lock cache
- **AND** `compile_command` is absent from both the response payload and OpenAPI schema, and no HTTP write endpoints exist for languages

#### Scenario: Creating a problem or contest defaults allowed languages to C and C++ without O2
- **WHEN** an administrator opens the problem creation form or contest creation form
- **THEN** the allowed language checkboxes render in the canonical catalog order and pre-select only `C 11` (`C`) and `C++ 11` (`C++`)
- **AND** editing an existing problem or editing/copying an existing contest preserves its saved allowed languages

### Requirement: Public tag listing and `tag:manage` admin CRUD keep tag bindings consistent
`GET /api/tags` MUST return enabled tags with optional escaped keyword search, loading unfiltered (`keyword = None`) reads via `get_or_load_locked` (`tags_global` epoch) and bypassing cache on keyword search. Admin `/api/admin/tags` MUST require `tag:manage`, validate non-empty names (`<= 32` chars) and `#RRGGBB` hex colors, map duplicates to `409 TagAlreadyExists` and missing IDs to `404 TagNotFound`, clean `problem_tag`/`issue_tag` on delete, and commit `operation_log` with `tags_global` bump.

#### Scenario: Duplicate tag name returns 409 TagAlreadyExists
- **WHEN** an admin with `tag:manage` creates or renames a tag to an existing tag name
- **THEN** the API returns HTTP 409 `ErrorCode::TagAlreadyExists` without advancing `tags_global`

#### Scenario: Deleting a tag cleans problem and issue tag associations atomically
- **WHEN** an admin with `tag:manage` calls `DELETE /api/admin/tags/{id}` for an existing tag
- **THEN** associated `problem_tag` and `issue_tag` rows, the `tag` row, `operation_log`, and `cache_epoch(tags_global)` bump commit atomically
