# Design: Step 8.5 — `go-judge` Defense-in-Depth Hardening, 7-Language Image, Bearer Auth Fix, and Admin Compile Dry-Run API

## 1. Real-World Protocol Fix: `Authorization: Bearer <token>`

Empirically verified against `docker.io/criyle/go-judge@sha256:b003d18ac215fc0f2ddde4ebc38289ec920576f90f90928f01376c5cd978d21a` with `ES_AUTH_TOKEN=probe123`:
- `GET /version` → `200` without auth (safe for Docker `HEALTHCHECK` without exposing secrets).
- `POST /run`, `GET /file`, `POST /file`, `DELETE /file/{id}` → `401` with `X-Auth-Token` or `Authorization: Token`; **`200` exclusively with `Authorization: Bearer <token>`**.

Changes in `backend/apps/rhenium-judger/src/sandbox/mod.rs`:
- Update `HttpGoJudgeClient::request` (`mod.rs:105-111`) from `.header("X-Auth-Token", &self.token)` to `.bearer_auth(&self.token)` (which emits `Authorization: Bearer <token>`).
- Add a mock HTTP server test in `backend/apps/rhenium-judger/tests/judger_engine.rs` verifying `HttpGoJudgeClient` sends `Authorization: Bearer <token>` on `/run`, `/file` upload, and `/file/{id}` delete (and omits the header when token is empty).

## 2. Admin SPJ & Interactive Compile Dry-Run API (`rhenium-api`)

### 2.1 Configuration (`backend/crates/rhenium-infra/src/config.rs`)
- Add `pub judger_internal_token: Option<String>` to `ApiConfig`.
- Load exclusively from `JUDGER_INTERNAL_TOKEN` environment variable: trimmed non-empty → `Some(token)`, unset or blank → `None`.
- Reject any `judger_internal_token` key in `config/api.example.toml` (`#[serde(deny_unknown_fields)]` already enforces this on `ApiServerFile`).
- Replace `#[derive(Debug)]` on `ApiConfig` with a manual `std::fmt::Debug` implementation that redacts `judger_internal_token` (as `"[REDACTED]"` when `Some` or `None` without leaking plaintext) and `redis_url` / `bootstrap_admin` cleanly while keeping `PartialEq, Eq`.
- Add unit tests in `backend/crates/rhenium-infra/src/config_tests.rs` verifying env loading, blank → `None`, TOML rejection, and `Debug` redaction.

### 2.2 Handler & OpenAPI (`backend/apps/rhenium-api/src/checker_compile.rs`)
- Promote already-locked `reqwest.workspace = true` from `[dev-dependencies]` to `[dependencies]` in `backend/apps/rhenium-api/Cargo.toml` (zero new external crates or lockfile version changes).
- Create focused module `backend/apps/rhenium-api/src/checker_compile.rs` (`<= 220` lines):
  - State extractor struct `JudgerCompileClient` (held on `AppState` via `FromRef<AppState>`):
    - `client: reqwest::Client` (`connect_timeout = 2s`, `timeout = 35s`)
    - `base_url: String` (trimmed `config.judger_internal_url`)
    - `internal_token: Option<String>` (`config.judger_internal_token`)
  - DTOs (registered in `openapi.rs` `components(schemas(...))`):
    - `CompileCheckerRequest { pub code: String, pub language: String }` (`#[derive(Debug, Deserialize, Serialize, ToSchema)]`, `#[serde(deny_unknown_fields)]`)
    - `CompileCheckerResponse { pub ok: bool, pub compile_output: Option<String> }` (`#[derive(Debug, Deserialize, Serialize, ToSchema)]`)
  - Routes (mounted in `rhenium-api` `authenticated` tier under `/api/admin/problems`, protected by `require_permission_middleware(perm::PROBLEM_UPDATE)` so auth + RBAC run before body extraction):
    - `POST /api/admin/problems/compile-spj` (`operation_id = "compile_spj"`, tag `"Problems"`, `security(("bearer_auth" = []), ("cookie_auth" = []))`)
    - `POST /api/admin/problems/compile-interactive` (`operation_id = "compile_interactive"`, tag `"Problems"`, `security(("bearer_auth" = []), ("cookie_auth" = []))`)
  - Validation & Forwarding semantics:
    1. If `internal_token` is `None` or empty → return `AppError::service_unavailable("judger compile service is not configured")` (`503`, fail-closed without issuing an outbound HTTP call).
    2. Validate `code` (trimmed non-empty, `code.len() <= 65_536`, `!code.contains('\0')`) and `language` (trimmed non-empty, `language.len() <= 64`, `!language.contains('\0')`) → `400 ErrorCode::ValidationFailed`.
    3. Forward JSON `{ code, language }` to `{base_url}/internal/compile-spj` or `{base_url}/internal/compile-interactive` with header `X-Internal-Token: <token>`.
    4. Response mapping:
       - Upstream `200`: parse `ApiResponse<CompileCheckerResponse>`, return `Ok(ApiResponse::ok(data))` (if `data` missing or malformed, map to `503 ServiceUnavailable` without leaking raw body).
       - Upstream `400`: parse error message if present or generic `"invalid checker language or code"`, return `400 ErrorCode::ValidationFailed`.
       - Upstream `401`, `503`, `5xx`, timeout, or transport error: log internally via `tracing::warn!` (never logging token) and return `503 ErrorCode::ServiceUnavailable` with a generic redacted message.
- Register `checker_compile::compile_spj`, `checker_compile::compile_interactive`, `CompileCheckerRequest`, and `CompileCheckerResponse` in `backend/apps/rhenium-api/src/openapi.rs`.
- Add route-tier & handler tests in `backend/apps/rhenium-api/src/router_tests.rs` (401 unauth, 403 missing `problem:update`, 503 unset token, 400 validation, 200 mock judger ok/CE, 503 upstream failure redaction).
- Update `backend/apps/rhenium-api/tests/live_e2e.rs` OpenAPI operation count assertion (`108` → `110`) and run `./scripts/sync-contracts.sh`.

## 3. Custom 7-Language `Dockerfile.go-judge` & `Dockerfile.judger` Fix

### 3.1 `deploy/docker/Dockerfile.go-judge`
- Base: `FROM docker.io/criyle/go-judge@sha256:b003d18ac215fc0f2ddde4ebc38289ec920576f90f90928f01376c5cd978d21a`
- Install minimal packages with `--no-install-recommends` and clean apt lists:
  - `g++`, `gcc`, `python3`, `default-jdk-headless`, `rustc`, `golang-go`, `curl`, `ca-certificates`
- Download pinned official `MikeMirzayanov/testlib` (`4f3df1d02ff0d5c8c29195b3c7dbec6db45118df`) to `/usr/include/testlib.h` and verify its exact SHA-256 (`70683174e7e4d99a5ee46d47aa4fa2d12fc85631443181a12a2e5023152397f0`) via `sha256sum -c -`, setting `0644` permissions (automatically bind-mounted read-only into sandboxes under `/usr`).
- Add `HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --retries=5 CMD curl -fsS http://127.0.0.1:5050/version || exit 1`.
- Preserve upstream `WORKDIR` and `ENTRYPOINT` (`/opt/go-judge` reading `/opt/mount.yaml` and `ES_*` environment variables).

### 3.2 `deploy/docker/Dockerfile.judger`
- Copy `config/languages.toml` alongside `backend` in the builder stage (`COPY config/languages.toml ./config/languages.toml`) so `include_str!("../../../../config/languages.toml")` compiles cleanly.
- Create `/data/rhenium/judge/testcase` (instead of `/data/rhenium/testcases`) owned by `rhenium:rhenium`.

## 4. Defense-in-Depth Compose & Environment Hardening (ADR-0002)

### 4.1 `deploy/compose.prod.yml`
- `go-judge`:
  - `build: { context: .., dockerfile: deploy/docker/Dockerfile.go-judge }` (reproducible 7-language + `testlib.h` image).
  - Retain `privileged: true` per ADR-0002 for deterministic nested cgroup v2 (`cpu`, `memory`, `pids`) and embedded Moby seccomp across Docker/Podman.
  - `environment`:
    - `ES_AUTH_TOKEN: ${GO_JUDGE_TOKEN:?Set GO_JUDGE_TOKEN}`
    - `ES_NO_FALLBACK: "true"`
    - `ES_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-1h}`
    - `ES_RELEASE: "true"`
    - `ES_PARALLELISM: ${GO_JUDGE_PARALLELISM:-8}`
  - `shm_size: ${GO_JUDGE_SHM_SIZE:-512m}`, `mem_limit: ${GO_JUDGE_MEM_LIMIT:-4g}`, `pids_limit: ${GO_JUDGE_PIDS_LIMIT:-1024}`.
  - Zero host ports, zero testcase volume mounts, attached strictly to `internal_judge_net` (`internal: true`).
- `rhenium-judger`:
  - Inject `GO_JUDGE_TOKEN: ${GO_JUDGE_TOKEN:?Set GO_JUDGE_TOKEN}`, `JUDGER_INTERNAL_TOKEN: ${JUDGER_INTERNAL_TOKEN:?Set JUDGER_INTERNAL_TOKEN}`, `JUDGER_NODE_ID: ${JUDGER_NODE_ID:-rhenium-judger-1}`, `GO_JUDGE_HTTP_TIMEOUT_SECS: ${GO_JUDGE_HTTP_TIMEOUT_SECS:-180}`.
  - `depends_on: go-judge: condition: service_healthy`, `rabbitmq: condition: service_started`.
  - Retain zero `DATABASE_URL` / `REDIS_URL`.
- `rhenium-api`:
  - Inject `JUDGER_INTERNAL_TOKEN: ${JUDGER_INTERNAL_TOKEN:?Set JUDGER_INTERNAL_TOKEN}`.

### 4.2 `deploy/compose.dev.yml`, `deploy/compose.infra.yml`, and `.env.example`
- Update `go-judge` in `compose.dev.yml` and `compose.infra.yml` to build `deploy/docker/Dockerfile.go-judge`, retain loopback-only `${DEV_BIND_HOST:-127.0.0.1}:5050:5050`, and set `ES_AUTH_TOKEN: ${GO_JUDGE_TOKEN:-change_me_sandbox_token}`, `ES_NO_FALLBACK: "true"`, `ES_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-1h}`, `ES_RELEASE: "true"`.
- Wire `JUDGER_INTERNAL_TOKEN: ${JUDGER_INTERNAL_TOKEN:-change_me_judger_internal_token}` and `JUDGER_NODE_ID: ${JUDGER_NODE_ID:-rhenium-judger-dev}` into `rhenium-judger` and `rhenium-api` in `compose.dev.yml`, and document them in `.env.example`.

## 5. Verification, Adversarial Testing, and Documentation Refresh

1. **Offline Gates**: `make fmt-check`, `CARGO_NET_OFFLINE=true make check`, `make openspec-validate`, `git diff --check`.
2. **Real Host Container Build & Adversarial Suite (Gemini)**:
   - Build `Dockerfile.go-judge`, `Dockerfile.judger`, `Dockerfile.api`, `Dockerfile.web` and verify container startup & healthchecks.
   - Run full 7-language + `#include "testlib.h"` SPJ + Interactive + Dual-Hop Admin Compile Dry-Run (`POST /api/admin/problems/compile-{spj,interactive}`) + `SIGTERM` zero-file-leak E2E against the newly built `go-judge` image with `ES_AUTH_TOKEN` + `ES_NO_FALLBACK=true`.
   - Run all 6 adversarial probes (auth rejection, fork bomb, memory bomb, output bomb, network egress block, filesystem escape/read probe) and capture evidence in `docs/audit/go-judge-isolation-review.md`.
3. **Documentation Sync**:
   - Refresh stale progress/blocker statements in `README.md`, `AGENTS.md` §6, and `docs/architecture.md` to match verified reality (including honest residual-risk documentation for `privileged: true` on shared hosts).
