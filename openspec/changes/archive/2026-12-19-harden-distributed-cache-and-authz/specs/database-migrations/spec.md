## ADDED Requirements

### Requirement: Authoritative cache epoch ledger and revocation outbox migration seeds global scopes
Migration `db/migrations/0006_cache_version_epochs.sql` MUST create `cache_epoch (scope TEXT, entity_id BIGINT DEFAULT 0, version BIGINT NOT NULL DEFAULT 1, updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), PRIMARY KEY (scope, entity_id))` seeding singleton scopes (`rbac_global`, `sysadmin_members`, `config_public`, `notices_global`, `tags_global`, `languages_global`, `problem_create`, `contest_create`, `user_create`, `issue_create`), and create `session_revocation_outbox` with due-retry index.

#### Scenario: Apply the cache epoch and revocation outbox migration on an existing database
- **WHEN** migration `0006_cache_version_epochs.sql` runs after `0005_problem_id_start_1000.sql`
- **THEN** `cache_epoch` exists with composite primary key `(scope, entity_id)` and all singleton scopes initialized at `version = 1`, and `session_revocation_outbox` exists with index `idx_session_revocation_outbox_due` without altering existing tables
