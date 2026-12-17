---
name: rhenium-api-db-change
description: Coordinate a Rhenium change across API behavior, PostgreSQL migrations, generated contracts, and frontend consumers.
---

# Rhenium API and Database Change

1. Read the [change workflow](../../../docs/standards/openspec-workflow.md), relevant OpenSpec capability and [database/API rules](../../../docs/standards/database-and-api.md). Trace the migration, Rust route and service, generated contract and frontend consumer. Separate intended behavior from implementation gaps.
2. For database changes verify ownership, transactions, references without foreign keys, idempotency, CAS, migration compatibility, rollback and post-commit invalidation. Add invariant tests during implementation.
3. For HTTP changes verify the [access policy](../../../docs/standards/security-and-testing.md), mounted middleware, response and error behavior, OpenAPI metadata and consumer types.
4. During implementation update annotations, consumers and generated artifacts using the explicit [contract workflow](../../../docs/standards/verification-commands.md). During review only inspect the diff and use non-writing checks.
5. Verify contracts, Rust and frontend tests, OpenSpec and the final diff. Preserve unrelated work and do not commit unless requested.
