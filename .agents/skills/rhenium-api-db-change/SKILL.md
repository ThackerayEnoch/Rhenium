---
name: rhenium-api-db-change
description: Coordinate a Rhenium change across API behavior, PostgreSQL migrations, generated contracts, and frontend consumers.
---

# Rhenium API and Database Change

1. Read the relevant OpenSpec capability, `docs/standards/database-and-api.md`, migration source, Rust route/service, and frontend consumer.
2. Define intended behavior first. Keep current implementation gaps separate from normative requirements.
3. For DB changes, assess transaction boundaries, no-FK application invariants, idempotency/CAS, migration compatibility, and cache invalidation. Add tests for invariants.
4. For API changes, define route access policy and error/response behavior. Ensure runtime middleware and OpenAPI security metadata agree.
5. OpenAPI owns HTTP types; use ts-rs only for non-HTTP contracts with a real consumer.
6. Update Rust annotations/types and frontend call sites; then run `make sync-contracts` only as the explicit generation step. Inspect generated diffs; never edit generated output by hand.
7. Finish with `make verify-contracts`, Rust/frontend tests, OpenSpec validation, and a status/diff review. Preserve unrelated work and do not commit unless asked.
