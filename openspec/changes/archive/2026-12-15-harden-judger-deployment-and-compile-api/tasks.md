# Tasks: Step 8.5 — Harden `go-judge` Deployment, Fix Bearer Auth, Add Admin Compile Dry-Run API, and Verify Container Stack

## 1. Batch 1: `go-judge` Bearer Auth Fix, `ApiConfig.judger_internal_token`, Admin Checker Compile API, and Contracts

- [x] 1.1 Fix `HttpGoJudgeClient` authentication header to match real `criyle/go-judge` `ES_AUTH_TOKEN`:
  - Update `backend/apps/rhenium-judger/src/sandbox/mod.rs` (`HttpGoJudgeClient::request`) to send `Authorization: Bearer <token>` via `.bearer_auth(&self.token)` instead of `X-Auth-Token`.
  - Add an HTTP mock server integration test in `backend/apps/rhenium-judger/tests/judger_engine.rs` verifying `Authorization: Bearer <token>` on `/run`, `POST /file`, and `DELETE /file/{id}` (and omitted header when token is empty).
- [x] 1.2 Add env-only redacted `ApiConfig.judger_internal_token` and admin SPJ/Interactive compile dry-run proxy in `rhenium-api`:
  - Add `pub judger_internal_token: Option<String>` (env `JUDGER_INTERNAL_TOKEN`, rejected in TOML) and redacted `Debug` impl on `ApiConfig` in `backend/crates/rhenium-infra/src/config.rs`, with unit tests in `backend/crates/rhenium-infra/src/config_tests.rs`.
  - Promote workspace `reqwest` to `[dependencies]` in `backend/apps/rhenium-api/Cargo.toml` (zero new external crate versions).
  - Add `backend/apps/rhenium-api/src/checker_compile.rs` exposing `POST /api/admin/problems/compile-spj` and `POST /api/admin/problems/compile-interactive` (`problem:update` permission middleware, fail-closed `503` when token unset, payload validation, bounded `35s` timeout, redacted upstream errors).
  - Wire routes, `AppState` substate, and OpenAPI paths/schemas in `backend/apps/rhenium-api/src/main.rs` and `backend/apps/rhenium-api/src/openapi.rs`; add router & handler tests in `backend/apps/rhenium-api/src/router_tests.rs`; update operation count (`108` -> `110`) in `backend/apps/rhenium-api/tests/live_e2e.rs`; run `./scripts/sync-contracts.sh`.

## 2. Batch 2: Custom 7-Language `Dockerfile.go-judge`, `Dockerfile.judger` Fix, Hardened Compose Stack, and Docs Refresh

- [x] 2.1 Add `deploy/docker/Dockerfile.go-judge` and fix `deploy/docker/Dockerfile.judger`:
  - Create `deploy/docker/Dockerfile.go-judge` pinned to `docker.io/criyle/go-judge@sha256:b003d18ac215fc0f2ddde4ebc38289ec920576f90f90928f01376c5cd978d21a`, installing all 7 toolchains (`g++`, `gcc`, `python3`, `default-jdk-headless`, `rustc`, `golang-go`, `curl`, `ca-certificates`), installing SHA-256-verified `testlib.h` (`4f3df1d02ff0d5c8c29195b3c7dbec6db45118df`) at `/usr/include/testlib.h`, and adding a secret-free `/version` `HEALTHCHECK`.
  - Fix `deploy/docker/Dockerfile.judger` to `COPY config/languages.toml ./config/languages.toml` in builder and create `/data/rhenium/judge/testcase` in runtime.
- [x] 2.2 Harden Compose stacks, `.env.example`, and refresh stale project docs:
  - Update `deploy/compose.prod.yml`, `deploy/compose.dev.yml`, `deploy/compose.infra.yml`, and `.env.example` per ADR-0002 (custom `Dockerfile.go-judge`, retained `privileged: true` with `ES_NO_FALLBACK=true`, `ES_AUTH_TOKEN`, `ES_FILE_TIMEOUT=1h`, `ES_RELEASE=true`, container `mem_limit`/`pids_limit`/`shm_size`, `GO_JUDGE_TOKEN` + `JUDGER_INTERNAL_TOKEN` + `JUDGER_NODE_ID` wiring, zero `DATABASE_URL`/`REDIS_URL` on judger, loopback dev ports).
  - Refresh stale progress/blocker descriptions in `README.md`, `AGENTS.md` §6, and `docs/architecture.md` to reflect Steps 6.5–8.5 reality and the ADR-0002 residual risk boundary.
  - Run all offline gates (`make fmt-check`, `CARGO_NET_OFFLINE=true make check`, `make openspec-validate`, `git diff --check`).
