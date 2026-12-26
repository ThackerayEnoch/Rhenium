## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Migration 0015 extends baseline grants and revokes sessions only for changed roles
Migration 0015 MUST atomically add missing approved grants while retaining existing grants and revocation records. It MUST advance global RBAC only when a grant is inserted, and advance authorization, profile, and session epochs once per user bound to an affected role, appending the new session epoch to the revocation outbox.

#### Scenario: A populated 0014 database upgrades and safely replays
- **WHEN** migration 0015 runs on a seeded database with some grants already present, users bound to one or more changed roles, and an unrelated user
- **THEN** only missing grants are inserted, affected users advance once each, each appended revocation records the corresponding new session epoch, and unrelated users and pending rows remain unchanged
- **AND** replaying the SQL leaves grant and epoch rows, outbox rows, and outbox sequence unchanged

#### Scenario: Fresh and upgrade paths agree on every baseline grant
- **WHEN** ordered migrations plus seed, the generated `DB_init.sql`, standalone `schema.sql` plus seed, and an uncustomized populated 0014 database are compared after upgrade
- **THEN** every baseline role/permission pair matches, and both ordered and bundled initialization record migration 0015
