# Proposal

## Why

Rhenium's API and judger currently share one broad configuration shape, startup only initializes Redis in the API, and the infrastructure crate has connection configuration structs without connection-pool or reliable queue setup. The database bootstrap scripts only recognize the initial schema and skip all migrations once it exists, leaving the approved judge-version CAS design without its required submission column on existing databases.

## What Changes

- Add explicit behavior requirements for ordered, recorded PostgreSQL migrations, role-specific service configuration, fail-fast startup dependency connections, Redis-backed judge queue/status state, and reliable RabbitMQ judge messaging.
- Plan a new `0002_submission_judge_version.sql` migration adding `submission.judge_version BIGINT NOT NULL DEFAULT 1`, and update shell and PowerShell bootstrap paths to apply numbered migrations idempotently through container `psql`.
- Define the agreed RabbitMQ topology and delivery guarantees, including publisher confirms, manual acknowledgements, dead-letter routing, and JSON message encoding.
- Split API and judger configuration so the judger has no PostgreSQL or business Redis configuration, and remove those environment variables from the dev and prod judger services.
- Preserve existing public HTTP semantics. Startup readiness is established by successful dependency connections before serving, while the current public `/health` response remains unchanged and no readiness endpoint is introduced.
- Keep the existing `go-judge` privilege, network, and sandbox settings outside this change.

## Capabilities

### New Capabilities

- `database-migrations`: Ordered, recorded, idempotent PostgreSQL migration application, including adoption of databases initialized with `0001_init.sql`.
- `service-configuration`: API and judger configuration are isolated to each service's runtime responsibilities.
- `service-startup`: Required dependency connections complete before a service begins listening, with fail-fast startup errors.
- `judge-cache-queue`: Redis supports the agreed judge queue index and lightweight status-cache behavior.
- `judge-messaging`: RabbitMQ exposes the agreed judge task/result topology and reliable publishing and consumption behavior.

### Modified Capabilities

None. Existing `api-semantics` requirements remain unchanged because this plan does not change the public health endpoint or add a readiness HTTP contract.

## Impact

The planned implementation affects `backend/crates/rhenium-infra`, `backend/crates/rhenium-core`, `backend/apps/rhenium-api`, `backend/apps/rhenium-judger`, `db/migrations`, `scripts/infra-up.{sh,ps1}`, `scripts/rhenium.{sh,ps1}`, `deploy/compose.{dev,prod}.yml`, and `.env.example`. No HTTP endpoint or generated public contract change is planned. RabbitMQ and Redis connections are runtime dependencies for the API; RabbitMQ is a runtime dependency for the judger. Existing local modifications in the worktree must be preserved.
