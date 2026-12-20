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
