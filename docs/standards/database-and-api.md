# Database and API Contracts

## Database

The initial migration explicitly documents no foreign keys and application-maintained referential integrity. This records project intent; it does not prove all references are enforced. Any change that affects this decision must update the schema rationale and migration plan rather than silently adding/removing constraints.

Cross-table writes/deletes must use explicit SQLx transactions. Submission terminal-state changes are persisted by `rhenium-api` consuming `judge.result` with both `judge_version` and compare-and-set guards (`WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7)`), rather than `rhenium-judger` writing to PostgreSQL directly; counters must be atomic/idempotent; cache invalidation follows successful commit. These are design requirements and must be backed by database/integration tests as implementation appears. Use bind parameters and review migration lock/rollback behavior.

Each core table has a single owning domain crate for writes and cache invalidations, composing cross-table transactions by passing `&mut sqlx::Transaction`. Do not mirror full-table entities in `rhenium-infra`; consuming crates may define lightweight query-specific `FromRow` projections and read-only `JOIN` queries directly.

## API ownership

- OpenAPI generated from Rust annotations is the authoritative source for HTTP operations, request/response schemas, and security requirements; frontend HTTP types derive from it.
- ts-rs is reserved for non-HTTP shared contracts with a concrete consumer. Avoid duplicating HTTP DTOs between OpenAPI and ts-rs. Do not export internal queue payloads (`JudgeTaskMessage`, `JudgeResultMessage` in `rhenium-core`) into the public HTTP schema without a requirement.
- Current generated artifacts contain overlapping DTOs and expose `JudgeTaskMessage` in OpenAPI; treat this as known debt and converge during a reviewed contract change. Never hand-edit generated output.
- Runtime middleware and OpenAPI security metadata must agree. Specifically, protected submission/admin-monitor routes currently lack OpenAPI security declarations; do not claim parity until the generated contract is corrected and diff-verified.

## Verification

`make verify-contracts` exports into a temporary directory and compares OpenAPI, ts-rs, and frontend bindings without changing tracked contract files. `make sync-contracts` is the explicit write-back command.
