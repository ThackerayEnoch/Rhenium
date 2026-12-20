# database-migrations Spec Delta

## ADDED Requirements

### Requirement: Submissions are indexed by user, problem, and descending id for latest-attempt lookups
Migration `db/migrations/0007_submission_user_problem_idx.sql` MUST idempotently create index `idx_submission_user_problem_id` on `submission (user_id, problem_id, id DESC)` without altering existing tables or rows.

#### Scenario: Apply the submission user-problem index migration
- **WHEN** migration `0007_submission_user_problem_idx.sql` runs after `0006_cache_version_epochs.sql` on an empty or existing database
- **THEN** `submission` has index `idx_submission_user_problem_id` covering `(user_id, problem_id, id DESC)` and existing rows remain unchanged
