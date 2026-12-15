# problem-tags-and-languages Delta Specification

## MODIFIED Requirements

### Requirement: Public language catalog is read-only, cached, and hides compile commands
`GET /api/languages` MUST be publicly accessible, return enabled languages ordered by `sort_order ASC, id ASC` (seeded with 7 languages: `C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17`, `Rust`, `Go`; `C++ 17` and `C++ 20` enabled for SPJ), cache results under `RedisKey::AllLanguages`, and MUST NEVER expose `compile_command`. No HTTP write endpoints for languages MUST exist.

#### Scenario: Anonymous client lists supported languages
- **WHEN** a client requests `GET /api/languages` on a seeded database
- **THEN** the response returns the 7 enabled languages (`C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17`, `Rust`, `Go`) ordered by `sort_order ASC, id ASC` with `id`, `name`, `description`, `starter_code`, `is_spj`, and `sort_order`
- **AND** `compile_command` is absent from both the response payload and OpenAPI schema
