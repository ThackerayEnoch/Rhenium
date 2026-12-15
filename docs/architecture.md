# Rhenium Architecture and Readiness

**Status date:** 2026-12-15. Facts below describe the checked-in implementation at this date; go-judge host validation is documented and the remaining application image builds are pending.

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

The workspace currently has 10 members. `rhenium-core` has no internal-crate dependencies (holding `JudgeTaskMessage` and shared core contracts), though it depends on Axum for `IntoResponse` and is not fully transport-independent. Keep cross-domain orchestration out of this crate. The API binary composes module routers and starts the `judge.result` consumer in its background during startup via `rhenium_submission::spawn_judge_result_consumer`; future cross-domain business orchestration should live in dedicated application modules under `apps/rhenium-api` rather than accumulate in `main.rs`.

**Judger topology (stateless worker):**
- `rhenium-judger` runs as a stateless compute/sandbox worker with no PostgreSQL credentials, no Redis business cache access, and no dependencies on domain crates (`rhenium-submission`, etc.).
- `rhenium-api` dispatches self-contained `JudgeTaskMessage` payloads to `judge.task`, and runs a background consumer on `judge.result` to persist terminal results (`judge_version` + CAS guard), update statistics atomically, and invalidate caches.
- `rhenium-judger` consumes `judge.task`, reads testcase files under `/data/rhenium/judge/testcase`, executes Default/SPJ/Interactive evaluation through go-judge, and publishes results to `judge.result`.
- `config/languages.toml` defines the seven supported language toolchains. `/internal/compile-spj` and `/internal/compile-interactive` require constant-time `X-Internal-Token` validation and fail closed when `JUDGER_INTERNAL_TOKEN` is unset. The API exposes authenticated compile proxy paths protected by `problem:update`; `HttpGoJudgeClient` sends `GO_JUDGE_TOKEN` as `Authorization: Bearer`.

## Core infrastructure and startup facts

- `rhenium-infra` provides:
  - `PgConfig` pool configuration (`DB_MAX_CONNECTIONS`, `DB_MIN_CONNECTIONS`, `DB_ACQUIRE_TIMEOUT_SECS`, `DB_IDLE_TIMEOUT_SECS`, `DB_MAX_LIFETIME_SECS` with defaults), fail-fast `PgPoolOptions::connect`, and `db::ping` (`SELECT 1`);
  - Centralized `RedisKey` registration including `JudgePendingQueue` (`ZSet`) and `SubmissionStatus(SubmissionId)` (`String` JSON with 30s intermediate / jittered 1800s terminal TTL), `CacheClient` queue indexing, bounded `JudgeStatusCache`, and Lua monotonic CAS protection;
  - RabbitMQ topology and client assembly (`rhenium.judge.exchange`, `judge.task`, `judge.result`, `judge.dlx`, `judge.task.dlq`, `judge.result.dlq`), publisher confirms, manual-ack `consume` (`no_ack: false`), and plain JSON payloads;
  - Split `ApiConfig` and `JudgerConfig` so `rhenium-judger` does not read `DATABASE_URL` or `REDIS_URL`.
- `rhenium-api` connects PostgreSQL, Redis, and RabbitMQ fail-fast before HTTP binding; `rhenium-judger` connects RabbitMQ fail-fast before HTTP binding. Both queue loops and `judge.result` persistence handlers are implemented.
- `rhenium-core/src/judge.rs` keeps the existing schema-exported `JudgeTaskMessage` unchanged for contract stability and adds internal queue wire types (`InternalJudgeTask`, `InternalJudgeResult`, `JudgeResultState`) carrying distinct `problem_judge_version` and `submission_judge_version` fields.
- `db/migrations/0002_submission_judge_version.sql` adds `submission.judge_version BIGINT NOT NULL DEFAULT 1`; migrations `0003` and `0004` add the intermediate submission index and problem judge case mode. Container `psql` bootstrap/init scripts apply numbered migrations in ascending order with an atomic `schema_migrations` ledger.

## Runtime/API Facts and Contracts

- The API router has five tiers: `public`, `optional_auth`, `authenticated`, `upload`, and `admin_monitor`. Public routes have no session middleware, `optional_auth` uses `optional_auth_middleware`, authenticated and upload routes use `require_auth_middleware`, and `admin_monitor` adds `require_permission_middleware`. Upload tiers also enforce upload-specific body limits. Submission routes use `/api/submissions*` and `/api/admin/rejudge`; placeholder ping routes have been removed.
- `AppError` implements Axum `IntoResponse` and maps to the shared JSON envelope.
- The checked-in OpenAPI contract contains 89 paths, 110 operations, and 230 schemas. Protected HTTP operations declare their cookie/Bearer security requirements.
- `/api/admin/problems/compile-spj` and `/api/admin/problems/compile-interactive` proxy authenticated, `problem:update`-guarded requests to the judger's token-protected compile routes.
- The monitor implements system/worker health, overview, stuck-submission monitoring, and system-error/operation-log queries and resolution under its monitor permissions.

## Database and contracts

The initial migration and requirements document explicitly state a no-foreign-key design, with referential integrity maintained in application logic. This is a documented design choice, not proof that every invariant is currently enforced. Cross-table transaction, CAS, idempotent counter, and cache-invalidation rules remain requirements that need implementation-level tests.

OpenAPI is authoritative for HTTP request/response contracts. Use ts-rs only for non-HTTP cross-boundary types with a real consumer; do not create a second frontend source for HTTP DTOs. `JudgeTaskMessage` is an internal queue contract and should not be exposed through HTTP OpenAPI absent a specific consumer requirement. Existing generated overlap is technical debt, not an excuse to edit generated files manually.

## Judge Isolation and Deployment Readiness

`deploy/docker/Dockerfile.go-judge` pins the upstream image by digest, installs the configured language toolchains and checksum-verified `testlib.h`, and adds a `/version` health check. Development Compose publishes go-judge only on `127.0.0.1:5050`; production has no host port and connects go-judge only to `internal_judge_net`. Both retain `privileged: true` per ADR-0002, with `ES_NO_FALLBACK=true`, Bearer `ES_AUTH_TOKEN`, `ES_FILE_TIMEOUT=1h`, and configured resource limits in production. These controls do not prove safe isolation.

The `Dockerfile.go-judge` image build and all six adversarial isolation tests passed on the audited host; see [`docs/audit/go-judge-isolation-review.md`](audit/go-judge-isolation-review.md). This supports **Conditional GO** for self-hosted, teaching, and controlled-contest deployments under the report's conditions. Public high-adversity submissions require a separate judge VM/host because the outer container retains `privileged: true`. The Dockerfile builds for `Dockerfile.{api,judger,frontend-dev,web}` remain unverified. Do not treat the go-judge host results as proof that the complete application stack is ready.

## Deployment readiness

`deploy/compose.dev.yml`, `deploy/compose.infra.yml`, and `deploy/compose.prod.yml` use `deploy/docker/Dockerfile.go-judge`. Its build and six adversarial tests passed on the audited host. Builds for `Dockerfile.{api,judger,frontend-dev,web}` remain unverified pending a host with normal registry throughput. The controlled-deployment Conditional GO and public high-adversity VM requirement are documented in `docs/audit/go-judge-isolation-review.md`.
