# database-migrations Specification

## Purpose

Defines how Rhenium applies PostgreSQL schema changes in a repeatable, ordered way while preserving data in databases initialized by earlier bootstrap scripts.

## Requirements

### Requirement: PostgreSQL migrations are applied once in numeric order
The database bootstrap process MUST apply unapplied numbered SQL migration files in ascending version order and record each migration only after it succeeds.

#### Scenario: Initialize a new database
- **WHEN** the bootstrap process runs against an empty database with numbered migration files
- **THEN** it applies the files in ascending numeric order
- **AND** records each successfully applied migration
- **AND** stops without recording a migration whose SQL execution fails

#### Scenario: Continue an existing database initialized by migration 0001
- **WHEN** the bootstrap process finds the existing schema created by `0001_init.sql` and no migration ledger entry for that baseline
- **THEN** it records the baseline migration as applied without rerunning its non-idempotent DDL
- **AND** applies later unapplied migrations in numeric order

#### Scenario: Repeat bootstrap after migrations are applied
- **WHEN** the bootstrap process runs again after all discovered migration files have successful ledger entries
- **THEN** it does not reapply those migration files
- **AND** preserves existing application data

### Requirement: Submission judge versions have a non-null initial value
Every submission row MUST carry a `judge_version` value suitable for compare-and-set protection of judge results.

#### Scenario: Apply the submission judge-version migration
- **WHEN** migration `0002_submission_judge_version.sql` is applied to a database whose submission table was created by `0001_init.sql`
- **THEN** the submission table contains `judge_version BIGINT NOT NULL DEFAULT 1`
- **AND** existing submission rows have `judge_version = 1`

### Requirement: Intermediate submissions are indexed by updated_at for stuck-submission monitoring
Migration `db/migrations/0003_submission_intermediate_idx.sql` MUST create a partial index `idx_submission_intermediate_updated` on `submission (updated_at ASC) WHERE status IN (5, 6, 7)` so stuck-submission scans remain bounded to active intermediate rows.

#### Scenario: Apply the submission intermediate partial index migration
- **WHEN** migration `0003_submission_intermediate_idx.sql` is applied after `0002_submission_judge_version.sql`
- **THEN** `submission` has partial index `idx_submission_intermediate_updated` covering `updated_at ASC` for statuses `5`, `6`, and `7`

### Requirement: Problem identity sequence starts at 1000 on fresh databases
Migration `db/migrations/0005_problem_id_start_1000.sql` MUST advance the `problem.id` identity sequence to `GREATEST(1000, COALESCE((SELECT MAX(id) + 1 FROM problem), 1000))` without modifying existing rows.

#### Scenario: Apply the problem ID start migration on an empty database
- **WHEN** migration `0005_problem_id_start_1000.sql` runs on a database with no rows in `problem`
- **THEN** the next inserted `problem` row receives `id = 1000`

#### Scenario: Apply the problem ID start migration on a migrated database
- **WHEN** migration `0005_problem_id_start_1000.sql` runs on a database whose maximum `problem.id` is `2500`
- **THEN** existing rows remain unchanged and the next inserted `problem` row receives `id = 2501`

### Requirement: Authoritative cache epoch ledger and revocation outbox migration seeds global scopes
Migration `db/migrations/0006_cache_version_epochs.sql` MUST create `cache_epoch (scope TEXT, entity_id BIGINT DEFAULT 0, version BIGINT NOT NULL DEFAULT 1, updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), PRIMARY KEY (scope, entity_id))` seeding singleton scopes (`rbac_global`, `sysadmin_members`, `config_public`, `notices_global`, `tags_global`, `languages_global`, `problem_create`, `contest_create`, `user_create`, `issue_create`), and create `session_revocation_outbox` with due-retry index.

#### Scenario: Apply the cache epoch and revocation outbox migration on an existing database
- **WHEN** migration `0006_cache_version_epochs.sql` runs after `0005_problem_id_start_1000.sql`
- **THEN** `cache_epoch` exists with composite primary key `(scope, entity_id)` and all singleton scopes initialized at `version = 1`, and `session_revocation_outbox` exists with index `idx_session_revocation_outbox_due` without altering existing tables

### Requirement: Submissions are indexed by user, problem, and descending id for latest-attempt lookups
Migration `db/migrations/0007_submission_user_problem_idx.sql` MUST idempotently create index `idx_submission_user_problem_id` on `submission (user_id, problem_id, id DESC)` without altering existing tables or rows.

#### Scenario: Apply the submission user-problem index migration
- **WHEN** migration `0007_submission_user_problem_idx.sql` runs after `0006_cache_version_epochs.sql` on an empty or existing database
- **THEN** `submission` has index `idx_submission_user_problem_id` covering `(user_id, problem_id, id DESC)` and existing rows remain unchanged

### Requirement: Legacy non-binary problem visibility values are normalized to hidden and constrained by CHECK
Migration `db/migrations/0011_normalize_problem_visibility.sql` MUST idempotently normalize any `problem.visibility NOT IN (1, 2)` row to `2` (hidden), bump affected `cache_epoch` scopes only when rows change, and add `chk_problem_visibility CHECK (visibility IN (1, 2))`. `db/legacy-migration/migrate_mysql_to_pg.py` MUST map legacy `problem.auth` fail-closed (`1` when `auth == 1`, else `2`).

#### Scenario: Migration 0011 normalizes visibility 0 and 3 to 2 and enforces CHECK idempotently
- **WHEN** `db/migrations/0011_normalize_problem_visibility.sql` runs on a database containing problems with `visibility = 0`, `visibility = 1`, `visibility = 2`, and `visibility = 3`
- **THEN** rows with `visibility = 0` and `visibility = 3` become `visibility = 2`, rows with `visibility = 1` and `visibility = 2` remain unchanged with untouched `updated_at`, `cache_epoch` increments only for the updated problem IDs and `problem_create`, and subsequent inserts/updates with `visibility = 0` fail with `chk_problem_visibility`
- **AND** running `0011_normalize_problem_visibility.sql` a second time updates zero rows, leaves `updated_at` and `cache_epoch` unchanged, and succeeds cleanly

#### Scenario: Legacy MySQL importer normalizes non-public auth values fail-closed to hidden
- **WHEN** `db/legacy-migration/migrate_mysql_to_pg.py` imports legacy problems with `auth` values `0`, `1`, `2`, `3`, and `NULL`
- **THEN** only `auth = 1` is written as `visibility = 1`, and `0`, `2`, `3`, and `NULL` are written as `visibility = 2`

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

### Requirement: Migration 0014 idempotently grants teacher user:update and admin role:assign and syncs consolidated DB files
Migration `db/migrations/0014_rbac_role_hierarchy_and_grants.sql` MUST idempotently grant `(teacher, user:update)` and `(admin, role:assign)` without foreign keys, advancing epochs and appending `session_revocation_outbox(user_id, min_session_epoch)` only on insert. Consolidated DB files MUST include its grants alongside subsequent migrations.

#### Scenario: Migration 0014 upgrades an existing seeded database, preserves pending outbox rows, and replays cleanly with zero writes
- **WHEN** migration 0014 runs in isolation on a pre-0014 database with single-role, dual-role, and unaffected users, with one or both grants missing
- **THEN** it inserts only missing grants, advances global RBAC once, and advances affected user epochs once with an appended matching session revocation
- **AND** existing outbox rows and unaffected users are preserved, and a direct replay changes zero rows

#### Scenario: Pre-existing grant survives cutover, compensating rollback, and re-upgrade without duplicates
- **WHEN** an isolated PostgreSQL database already has one grant before 0014, and an operator stops old writers, records and applies the delta, rolls back only the newly added grant while advancing affected epochs and removing version 14 from the ledger, and then reapplies 0014
- **THEN** the pre-existing grant survives, affected users receive new session epochs and outbox rows on rollback and re-upgrade, and the final database has both grants without duplicates

#### Scenario: Fresh databases across migrations, DB_init.sql, and schema.sql match through 0014
- **WHEN** the complete installation paths include 0014
- **THEN** all paths contain `(teacher, user:update)` and `(admin, role:assign)`, and share the fresh cache epochs `rbac_global = 1`, `config_public = 3`, and `languages_global = 3`

### Requirement: Migration 0015 extends baseline grants and revokes sessions only for changed roles
Migration 0015 MUST atomically add missing approved grants while retaining existing grants and revocation records. It MUST advance global RBAC only when a grant is inserted, and advance authorization, profile, and session epochs once per user bound to an affected role, appending the new session epoch to the revocation outbox.

#### Scenario: A populated 0014 database upgrades and safely replays
- **WHEN** migration 0015 runs on a seeded database with some grants already present, users bound to one or more changed roles, and an unrelated user
- **THEN** only missing grants are inserted, affected users advance once each, each appended revocation records the corresponding new session epoch, and unrelated users and pending rows remain unchanged
- **AND** replaying the SQL leaves grant and epoch rows, outbox rows, and outbox sequence unchanged

#### Scenario: Fresh and upgrade paths agree on every baseline grant
- **WHEN** ordered migrations plus seed, the generated `DB_init.sql`, standalone `schema.sql` plus seed, and an uncustomized populated 0014 database are compared after upgrade
- **THEN** every baseline role/permission pair matches, and both ordered and bundled initialization record migration 0015
