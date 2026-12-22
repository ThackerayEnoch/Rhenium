## MODIFIED Requirements

### Requirement: Public language catalog is read-only, cached, and hides compile commands
`GET /api/languages` MUST run behind the global login wall (`authenticated`), return enabled languages ordered by `sort_order ASC, id ASC` (seeded with 12 languages: `C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`, `Python 3`, `Java 17`, `Rust`, `Go`; all 6 C++ variants enabled for SPJ), load via `get_or_load_locked` (`languages_global` epoch), and MUST NEVER expose `compile_command`. No HTTP write endpoints for languages MUST exist.

#### Scenario: Anonymous client lists supported languages
- **WHEN** an unauthenticated client requests `GET /api/languages`
- **THEN** the global login wall rejects the request with HTTP 401 `ErrorCode::AuthUnauthorized`

#### Scenario: Authenticated client lists supported languages
- **WHEN** an authenticated client requests `GET /api/languages` on a seeded or migrated database
- **THEN** the response returns the 12 enabled languages (`C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`, `Python 3`, `Java 17`, `Rust`, `Go`) ordered by `sort_order ASC, id ASC` with `id`, `name`, `description`, `starter_code`, `is_spj`, and `sort_order` via the distributed lock cache
- **AND** `compile_command` is absent from both the response payload and OpenAPI schema
