## ADDED Requirements

### Requirement: Problem identity sequence starts at 1000 on fresh databases
Migration `db/migrations/0005_problem_id_start_1000.sql` MUST advance the `problem.id` identity sequence to `GREATEST(1000, COALESCE((SELECT MAX(id) + 1 FROM problem), 1000))` without modifying existing rows.

#### Scenario: Apply the problem ID start migration on an empty database
- **WHEN** migration `0005_problem_id_start_1000.sql` runs on a database with no rows in `problem`
- **THEN** the next inserted `problem` row receives `id = 1000`

#### Scenario: Apply the problem ID start migration on a migrated database
- **WHEN** migration `0005_problem_id_start_1000.sql` runs on a database whose maximum `problem.id` is `2500`
- **THEN** existing rows remain unchanged and the next inserted `problem` row receives `id = 2501`
