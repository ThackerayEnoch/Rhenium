## ADDED Requirements

### Requirement: Intermediate submissions are indexed by updated_at for stuck-submission monitoring
Migration `db/migrations/0003_submission_intermediate_idx.sql` MUST create a partial index `idx_submission_intermediate_updated` on `submission (updated_at ASC) WHERE status IN (5, 6, 7)` so stuck-submission scans remain bounded to active intermediate rows.

#### Scenario: Apply the submission intermediate partial index migration
- **WHEN** migration `0003_submission_intermediate_idx.sql` is applied after `0002_submission_judge_version.sql`
- **THEN** `submission` has partial index `idx_submission_intermediate_updated` covering `updated_at ASC` for statuses `5`, `6`, and `7`
