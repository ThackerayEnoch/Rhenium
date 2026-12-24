## ADDED Requirements

### Requirement: Migration 0013 adds allow_legacy_login, no-FK binding table, and syncs schema.sql epochs
Migration `db/migrations/0013_add_allow_legacy_login_policy.sql` MUST reject non-object `auth.policy`, idempotently add `"allow_legacy_login": false` when absent (bumping `config_public` only on write), and create `legacy_hustoj_user_binding` without foreign keys. `migrate_mysql_to_pg.py`, `system-config-migration.sh`, seed, `DB_init.sql`, and `db/schema.sql` MUST stay synced through `0013` (`config_public = 3`, `languages_global = 3`).

#### Scenario: Applying migration 0013 preserves existing flags/metadata, enforces no-FK, rejects non-object values, and is idempotent
- **WHEN** `db/migrations/0013_add_allow_legacy_login_policy.sql` runs on a database whose `auth.policy` is `{"allow_register": false, "require_student_no": true}` (with existing description, visibility, actor, and timestamp)
- **THEN** `auth.policy.value` becomes `{"allow_register": false, "require_student_no": true, "allow_legacy_login": false}` while preserving all other fields/metadata, `cache_epoch('config_public', 0)` increments by 1, and `legacy_hustoj_user_binding` exists with `PRIMARY KEY (legacy_user_id)` and `UNIQUE (user_id)` and zero foreign-key constraints
- **AND** an already-enabled `allow_legacy_login: true` row or a repeat run of `0013` updates zero rows and leaves `updated_at` and `cache_epoch` unchanged
- **AND** a non-object `auth.policy` JSONB value causes `0013` to fail explicitly without corrupting the stored row

#### Scenario: Full migration suite verifies fresh-DB epochs, importer preflight, and reversible rollback/re-upgrade
- **WHEN** `bash scripts/tests/system-config-migration.sh` runs against isolated PostgreSQL and compares `db/DB_init.sql` with `--emit-init` and `db/schema.sql`, and `migrate_mysql_to_pg.py` is tested against pre-0013, empty-binding 0013, and non-empty-binding 0013 databases
- **THEN** `adopted`, `seeded`, `collision`, and `consolidated` checks pass, and fresh databases from `migrations`, `DB_init.sql`, and `db/schema.sql` all match `cache_epoch` defaults `config_public = 3` and `languages_global = 3`
- **AND** reversible rollback + re-upgrade on a non-empty `legacy_hustoj_user_binding` fixture preserves every binding row identically, creates zero duplicate accounts or roles, restores `allow_legacy_login = false`, and never infers ownership by bare username
- **AND** `migrate_mysql_to_pg.py` succeeds on pre-0013 and empty-binding 0013 databases, and aborts before any destructive truncate/write when `legacy_hustoj_user_binding` is non-empty
