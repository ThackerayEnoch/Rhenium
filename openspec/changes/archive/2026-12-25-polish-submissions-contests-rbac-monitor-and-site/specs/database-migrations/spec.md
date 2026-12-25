## ADDED Requirements

### Requirement: Migration 0014 idempotently grants teacher user:update and admin role:assign and syncs consolidated DB files
Migration `db/migrations/0014_rbac_role_hierarchy_and_grants.sql` MUST idempotently grant `(teacher, user:update)` and `(admin, role:assign)` without foreign keys, advancing epochs and appending `session_revocation_outbox(user_id, min_session_epoch)` only on insert. Consolidated DB files (`db/seed/001_init_rbac_languages.sql`, `db/DB_init.sql`, `db/schema.sql`, `scripts/tests/system-config-migration.sh`) MUST stay synced with documented cutover and compensating rollback.

#### Scenario: Migration 0014 upgrades an existing seeded database, preserves pending outbox rows, and replays cleanly with zero writes
- **WHEN** `db/migrations/0014_rbac_role_hierarchy_and_grants.sql` runs on a pre-0014 populated database containing an existing pending `session_revocation_outbox` row, a `teacher`-only user, an `admin`-only user, a dual-role (`teacher` + `admin`) user, and an ordinary `user` (both when both grants are missing and when only one grant is missing)
- **THEN** only missing grants are inserted, `cache_epoch('rbac_global', 0)` increments once, existing pending outbox rows are preserved untouched (with no unique constraint added on `user_id`), each affected user (including the dual-role `teacher`+`admin` user) advances `user_authz`/`user_profile`/`user_session` strictly once with an appended `session_revocation_outbox(user_id, min_session_epoch)` row equal to the new `user_session` epoch, and unaffected users remain untouched
- **AND** replaying `0014` a second time updates zero rows and leaves `cache_epoch` and `session_revocation_outbox` unchanged

#### Scenario: Pre-existing grant survives cutover, compensating rollback, and re-upgrade without duplicates
- **WHEN** an isolated PostgreSQL database already has one of the two grants prior to `0014`, stops old writers, records the pre-0014 delta, applies `0014`, runs single-transaction compensating rollback (revoking only the newly added grant, advancing affected epochs, appending `session_revocation_outbox`, and removing version `14` from `public.schema_migrations` without running the new seed), and then re-applies `0014`
- **THEN** the pre-existing grant is never lost during rollback, changed users receive new session epochs and outbox rows on both rollback and re-upgrade, and re-applying `0014` restores full grants with zero duplicate bindings

#### Scenario: Fresh databases across migrations, DB_init.sql, and schema.sql match through 0014
- **WHEN** `bash scripts/tests/system-config-migration.sh` runs against isolated PostgreSQL comparing `migrations + seed`, `db/DB_init.sql` (matching `--emit-init`), and `db/schema.sql + seed`
- **THEN** all three fresh databases contain `(teacher, user:update)` and `(admin, role:assign)` without `(teacher, role:assign)` and share identical fresh `cache_epoch` defaults (`rbac_global = 1`, `config_public = 3`, `languages_global = 3`)
