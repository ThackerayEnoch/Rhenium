# Design

## Context

See `proposal.md` for motivation and the capability deltas for required behavior. The current infra crate defines connection-setting structs but does not provide the corresponding PostgreSQL pool, Redis cache, or RabbitMQ topology assembly. `rhenium-api` currently connects only to Redis before binding, while `rhenium-judger` does not connect to RabbitMQ. The current `AppConfig` combines fields for both processes.

The `submission` table in `0001_init.sql` has no `judge_version` column. Both shell and PowerShell database initialization paths use a `user_account` table-presence check to decide whether to apply the entire initial migration, so existing databases skip later migrations. The checked-in `JudgeTaskMessage` currently has one `judge_version` field. Repository documentation also records that this schema-exported type appears in generated OpenAPI artifacts.

The worktree has existing staged/unstaged/untracked changes, including touched API/Judger manifests and entry points, scripts, and an untracked `judge.rs`. Implementation must preserve those contents and review diffs against that baseline. No worktree change outside this OpenSpec change is part of this planning batch.

## Goals / Non-Goals

**Goals:**

- Establish the approved contracts in the five new capability specs.
- Keep migration application outside API startup and within the existing container-`psql` operations scripts.
- Make required startup connections explicit before HTTP binding.
- Keep public API, generated OpenAPI artifacts, and `/health` semantics unchanged.
- Preserve the `go-judge` runtime and network security configuration exactly.

**Non-Goals:**

- Implement code in this planning batch.
- Introduce an HTTP readiness endpoint or alter OpenAPI/public API contracts.
- Change `go-judge` privileges, network exposure, or sandbox policy.
- Add an outbox table or change the approved migration approach.
- Cache source code, testcase file contents, or full diagnostic output in Redis.

## Decisions

### Keep migrations script-driven and track each successful version

Add a small migration ledger in PostgreSQL, keyed by the numeric migration version and retaining the migration filename and applied timestamp. The shell and PowerShell entry points enumerate `db/migrations/*.sql` in numeric order and execute only missing versions through the Postgres container's `psql`. A migration and its ledger entry must commit atomically so a process interruption cannot leave an applied migration unrecorded.

For databases initialized before the ledger existed, recognize the `0001_init.sql` baseline only after checking the baseline schema anchors used by this application. Record that baseline without rerunning its non-idempotent DDL, then apply later versions. If the database has no ledger and does not match the known baseline, stop and require investigation rather than guessing its migration state.

Add `0002_submission_judge_version.sql` as an additive migration. It adds `judge_version BIGINT NOT NULL DEFAULT 1` to `submission`, assigning version 1 to existing rows. The API will not invoke `sqlx::migrate!` at startup. This follows the approved script-driven option and avoids making application startup perform schema mutation.

### Split configuration by service ownership

Replace the combined config shape with `ApiConfig` and `JudgerConfig`. API configuration owns bind address and PostgreSQL, Redis, and AMQP settings. Judger configuration owns bind address, AMQP settings, go-judge settings, and judger concurrency. Compose and `.env.example` must expose only settings consumed by each service. Remove the judger's PostgreSQL and Redis variables and dependencies while retaining its RabbitMQ and go-judge runtime dependencies.

### Build and verify dependencies before binding

The API entry point loads `ApiConfig`, establishes its PostgreSQL pool, Redis connection manager, and RabbitMQ connection, then constructs shared state and binds the listener. Any required connection failure returns through the existing startup error path before the listener is created. The judger similarly establishes RabbitMQ before binding. Do not add dependency state to the existing HTTP `/health` response or claim that it is a readiness endpoint.

### Centralize judge cache keys and keep the queue metadata small

Register judge queue and status keys in the existing Redis key registry. Use a sorted set ordered by submission identifier for FIFO queue positions. Commit the submission first, then update the Redis queue and pending status, then publish the RabbitMQ task. If Redis indexing fails, do not publish as if the queue update succeeded and leave a recoverable failure for reconciliation.

Cache only bounded judge status/progress metadata. Keep intermediate-state retention short and terminal-state retention longer. Use the submission attempt version in compare-and-set ordering so stale attempts cannot overwrite a newer rejudge state. Keep testcase file bytes and source code out of Redis.

### Keep internal queue messages separate from the schema-exported type

Define internal RabbitMQ task and result payload types that carry both `problem_judge_version` and `submission_judge_version`. Use the former to select problem judge data and the latter to guard submission-attempt writes. Keep the existing schema-exported `JudgeTaskMessage` and generated OpenAPI artifacts unchanged in this change. This preserves the public contract boundary while allowing the queue protocol to carry the two independently versioned values.

### Use one agreed RabbitMQ exchange and explicit delivery outcomes

Declare the approved exchange, task/result queues, dead-letter exchange, and corresponding dead-letter queues with deterministic routing keys. Publish JSON message bodies, enable publisher confirms, and treat only a positive broker confirmation as publish success. Consumers use manual acknowledgements after handling; unprocessable messages are rejected without infinite requeue and routed to the matching dead-letter queue.

### Preserve an additive rollout and rollback path

Apply database migrations through the operator script before deploying binaries that rely on the new column. The migration is additive, and application rollback leaves the column and ledger intact. Do not automatically reverse applied schema changes. RabbitMQ topology and message-version changes require coordinated API/judger rollout because older binaries may not understand the new names or fields. Stop and drain old consumers before switching publishers to the new topology, or use a separately reviewed compatibility deployment if an overlap is required.

## Risks / Trade-offs

- [An incomplete or unrelated legacy schema may be mistaken for the `0001` baseline] → Check multiple application schema anchors and fail with a clear diagnostic if the baseline cannot be proven.
- [A migration may succeed while its ledger update fails] → Execute the migration SQL and ledger insert in one PostgreSQL transaction.
- [A partial infrastructure outage now prevents a process from starting] → Surface the specific dependency error in logs and rely on the process supervisor for restart policy; do not silently degrade.
- [Old and new RabbitMQ clients may not interoperate during rollout] → Coordinate the API and judger release and drain old queue consumers before switching.
- [The existing worktree contains local modifications in files this plan will eventually touch] → Before implementation, compare the exact baseline diff and preserve all pre-existing changes; add only task-scoped edits.
- [Internal queue payload versions could leak into generated HTTP contracts if schema-exported types are reused] → Keep RabbitMQ wire types internal and verify `make verify-contracts` remains clean.

## Migration Plan

1. Review and approve this change before implementation, as required for architectural and database changes.
2. Implement infrastructure clients, configuration split, startup assembly, cache behavior, and RabbitMQ topology in the ordered batches in `tasks.md`.
3. Run the database scripts against a clean database and a database created by the existing `0001_init.sql` path. Verify that repeat runs apply nothing twice and preserve existing rows.
4. Apply migrations before deploying updated API and judger binaries. Roll back binaries if necessary while retaining the additive column and migration ledger.
5. Verify queue confirmation, manual-ack, dead-letter, stale-version handling, startup fail-fast, unchanged generated contracts, and unchanged public health behavior before considering deployment ready.

## Open Questions

None. The existing judge cache strategy supplies the two-version semantics needed for the internal queue payloads.
