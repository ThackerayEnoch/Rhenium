## ADDED Requirements

### Requirement: Legacy non-binary problem visibility values are normalized to hidden and constrained by CHECK
Migration `db/migrations/0011_normalize_problem_visibility.sql` MUST idempotently normalize any `problem.visibility NOT IN (1, 2)` row to `2` (hidden), bump affected `cache_epoch` scopes only when rows change, and add `chk_problem_visibility CHECK (visibility IN (1, 2))`. `db/legacy-migration/migrate_mysql_to_pg.py` MUST map legacy `problem.auth` fail-closed (`1` when `auth == 1`, else `2`).

#### Scenario: Migration 0011 normalizes visibility 0 and 3 to 2 and enforces CHECK idempotently
- **WHEN** `db/migrations/0011_normalize_problem_visibility.sql` runs on a database containing problems with `visibility = 0`, `visibility = 1`, `visibility = 2`, and `visibility = 3`
- **THEN** rows with `visibility = 0` and `visibility = 3` become `visibility = 2`, rows with `visibility = 1` and `visibility = 2` remain unchanged with untouched `updated_at`, `cache_epoch` increments only for the updated problem IDs and `problem_create`, and subsequent inserts/updates with `visibility = 0` fail with `chk_problem_visibility`
- **AND** running `0011_normalize_problem_visibility.sql` a second time updates zero rows, leaves `updated_at` and `cache_epoch` unchanged, and succeeds cleanly

#### Scenario: Legacy MySQL importer normalizes non-public auth values fail-closed to hidden
- **WHEN** `db/legacy-migration/migrate_mysql_to_pg.py` imports legacy problems with `auth` values `0`, `1`, `2`, `3`, and `NULL`
- **THEN** only `auth = 1` is written as `visibility = 1`, and `0`, `2`, `3`, and `NULL` are written as `visibility = 2`
