# Rhenium Architecture and Readiness

**Status date:** 2026-11-30. Facts below describe the checked-in implementation at this date; planned controls are labeled separately.

## Repository boundaries

Rhenium is an independent repository. Its Rust workspace manifest and lockfile are under `backend/`; commands from the repository root must pass `--manifest-path backend/Cargo.toml` or run with `backend/` as their working directory. The frontend has its own `package.json` and pnpm lockfile.

## Current Rust dependency graph

Arrows mean direct Cargo dependencies (`A -> B` means A declares B in its manifest):

```text
rhenium-infra -> rhenium-core
rhenium-auth, rhenium-user, rhenium-problem, rhenium-contest,
rhenium-submission, rhenium-monitor -> rhenium-core + rhenium-infra
rhenium-api -> rhenium-core + rhenium-infra + auth/user/problem/contest/submission/monitor
rhenium-judger -> rhenium-core + rhenium-infra + rhenium-submission
```

The workspace currently has 10 members. `rhenium-core` has no internal-crate dependencies, but it depends on Axum for `IntoResponse`; it is not fully transport-independent. Keep cross-domain orchestration out of this crate. The API binary currently composes module routers; future business orchestration should move into explicit application services rather than accumulate in `main.rs`.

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
