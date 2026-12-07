# Rhenium Architecture and Readiness

**Status date:** 2026-12-07. Facts below describe the checked-in implementation at this date; planned controls are labeled separately.

## Repository boundaries

Rhenium is an independent repository. Its Rust workspace manifest and lockfile are under `backend/`; commands from the repository root must pass `--manifest-path backend/Cargo.toml` or run with `backend/` as their working directory. The frontend has its own `package.json` and pnpm lockfile.

## Current Rust dependency graph

Arrows mean direct Cargo dependencies (`A -> B` means A declares B in its manifest):

```text
rhenium-infra -> rhenium-core
rhenium-auth, rhenium-user, rhenium-problem, rhenium-contest,
rhenium-submission, rhenium-monitor -> rhenium-core + rhenium-infra
rhenium-api -> rhenium-core + rhenium-infra + auth/user/problem/contest/submission/monitor
rhenium-judger -> rhenium-core + rhenium-infra
```

The workspace currently has 10 members. `rhenium-core` has no internal-crate dependencies (holding `JudgeTaskMessage` and shared core contracts), though it depends on Axum for `IntoResponse` and is not fully transport-independent. Keep cross-domain orchestration out of this crate. The API binary currently composes module routers; future business orchestration and `judge.result` consumption should live in dedicated application modules under `apps/rhenium-api` rather than accumulate in `main.rs`.

**Target judge topology (stateless worker, planned):**
- `rhenium-judger` runs as a stateless compute/sandbox worker with no PostgreSQL credentials, no Redis business cache access, and no dependencies on domain crates (`rhenium-submission`, etc.).
- `rhenium-api` dispatches self-contained `JudgeTaskMessage` payloads to `judge.task`, and runs a background consumer on `judge.result` to persist terminal results (`judge_version` + CAS guard), update statistics atomically, and invalidate caches.
- `rhenium-judger` pulls from `judge.task`, reads local mounted testcase files according to the task version, executes compilation/judging via `go-judge`, and publishes results back to `judge.result` (queue consumer/producer loops are pending implementation).

## Core infrastructure and startup facts

- `rhenium-infra` provides:
  - `PgConfig` pool configuration (`DB_MAX_CONNECTIONS`, `DB_MIN_CONNECTIONS`, `DB_ACQUIRE_TIMEOUT_SECS`, `DB_IDLE_TIMEOUT_SECS`, `DB_MAX_LIFETIME_SECS` with defaults), fail-fast `PgPoolOptions::connect`, and `db::ping` (`SELECT 1`);
  - Centralized `RedisKey` registration including `JudgePendingQueue` (`ZSet`) and `SubmissionStatus(SubmissionId)` (`String` JSON with 30s intermediate / jittered 1800s terminal TTL), `CacheClient` queue indexing, bounded `JudgeStatusCache`, and Lua monotonic CAS protection;
  - RabbitMQ topology and client assembly (`rhenium.judge.exchange`, `judge.task`, `judge.result`, `judge.dlx`, `judge.task.dlq`, `judge.result.dlq`), publisher confirms, manual-ack `consume` (`no_ack: false`), and plain JSON payloads;
  - Split `ApiConfig` and `JudgerConfig` so `rhenium-judger` does not read `DATABASE_URL` or `REDIS_URL`.
- `rhenium-api` connects PostgreSQL, Redis, and RabbitMQ fail-fast before HTTP binding; `rhenium-judger` connects RabbitMQ fail-fast before HTTP binding. Queue consumer/producer loops and `judge.result` persistence handlers remain pending implementation.
- `rhenium-core/src/judge.rs` keeps the existing schema-exported `JudgeTaskMessage` unchanged for contract stability and adds internal queue wire types (`InternalJudgeTask`, `InternalJudgeResult`, `JudgeResultState`) carrying distinct `problem_judge_version` and `submission_judge_version` fields.
- `db/migrations/0002_submission_judge_version.sql` adds `submission.judge_version BIGINT NOT NULL DEFAULT 1`. Container `psql` bootstrap/init scripts (`scripts/infra-up.{sh,ps1}`, `scripts/rhenium.{sh,ps1}` via `scripts/lib/db-migrate.{sh,ps1}`) apply numbered migrations in ascending order with an atomic `schema_migrations` ledger and adopt verified `0001_init.sql` baselines.

## Runtime/API facts and known contract gap

- The API router mounts `/api/submission/*` and `/api/admin/monitor/*` behind `auth_middleware`; health, OpenAPI discovery, and current user/problem/contest ping routes are in the public router.
- `AppError` implements Axum `IntoResponse` and maps to the shared JSON envelope.
- The current OpenAPI output has no security scheme/requirements for protected operations. Treat runtime/OpenAPI parity as unresolved until annotations and generated output are corrected and verified.
- The judger exposes health/metrics and two `/internal/compile-*` placeholder handlers without application authentication. These handlers do not yet invoke go-judge; do not represent them as a functioning or approved judging API.

## Database and contracts

The initial migration and requirements document explicitly state a no-foreign-key design, with referential integrity maintained in application logic. This is a documented design choice, not proof that every invariant is currently enforced. Cross-table transaction, CAS, idempotent counter, and cache-invalidation rules remain requirements that need implementation-level tests.

OpenAPI is authoritative for HTTP request/response contracts. Use ts-rs only for non-HTTP cross-boundary types with a real consumer; do not create a second frontend source for HTTP DTOs. `JudgeTaskMessage` is an internal queue contract and should not be exposed through HTTP OpenAPI absent a specific consumer requirement. Existing generated overlap is technical debt, not an excuse to edit generated files manually.

## Judge isolation: release blocker

Both `deploy/compose.infra.yml` and `deploy/compose.prod.yml` currently configure go-judge with `privileged: true`. The infrastructure Compose file also publishes `5050:5050` without restricting the host bind address. These configurations are **not evidence of safe isolation**. The judger's compile routes are placeholders and do not consume `GO_JUDGE_TOKEN`.

**No production execution of untrusted submissions is approved** until a security review validates the host/kernel boundary, least privilege, namespaces/capabilities, seccomp and LSM profiles, device and filesystem exposure, network egress, resource limits, authentication between services, image provenance/pinning, and adversarial escape/resource-exhaustion tests. Documentation alone does not mitigate the runtime risk. Do not change Compose security settings without a separately approved implementation and compatibility test.

## Deployment readiness

`deploy/compose.dev.yml` (8-service dev stack) and `deploy/compose.prod.yml` now reference existing Dockerfiles (`deploy/docker/Dockerfile.api`, `deploy/docker/Dockerfile.judger`, `deploy/docker/Dockerfile.frontend-dev`, and `deploy/docker/Dockerfile.web`). Live container builds and runtime health checks must still be validated on a host with Docker Compose before claiming container-stack verification.
