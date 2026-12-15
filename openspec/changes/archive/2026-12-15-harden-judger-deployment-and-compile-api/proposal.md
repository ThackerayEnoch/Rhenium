# Change: Harden `go-judge` Deployment, Fix Bearer Auth, Add Admin Checker Compile API, and Verify Container Stack

## Why

Real `criyle/go-judge` testing revealed four gaps blocking deployable end-to-end judging: `HttpGoJudgeClient` sends `X-Auth-Token` whereas `go-judge` `ES_AUTH_TOKEN` strictly enforces `Authorization: Bearer <token>`; `Dockerfile.judger` omits `config/languages.toml` and creates the wrong testcase path; `go-judge` lacks a reproducible 7-language + `testlib.h` image and production defense-in-depth Compose flags (`ES_AUTH_TOKEN`, `ES_NO_FALLBACK=true`, `ES_FILE_TIMEOUT=1h`, container limits); and `rhenium-api` has no admin proxy to invoke `rhenium-judger`'s `/internal/compile-*` endpoints.

## What Changes

- **Fix `go-judge` Bearer Authentication**: Update `HttpGoJudgeClient` (`rhenium-judger`) to send `Authorization: Bearer <token>` when `GO_JUDGE_TOKEN` is non-empty, with updated unit/integration tests and spec wording.
- **Add Admin SPJ & Interactive Dry-Run Compile API**: Add env-only redacted `ApiConfig.judger_internal_token` (`JUDGER_INTERNAL_TOKEN`), expose `POST /api/admin/problems/compile-spj` and `POST /api/admin/problems/compile-interactive` in `rhenium-api` (`problem:update` permission, fail-closed `503` when unset), and sync OpenAPI/TS contracts (`89 paths / 110 ops`).
- **Custom 7-Language `go-judge` Image & Hardened Compose Stack**: Add pinned `deploy/docker/Dockerfile.go-judge` (7 toolchains + SHA-256-verified `testlib.h` + `/version` healthcheck), fix `deploy/docker/Dockerfile.judger`, and harden `deploy/compose.{prod,dev,infra}.yml` and `.env.example` (retaining `privileged: true` per ADR-0002 with `ES_NO_FALLBACK=true`, `ES_AUTH_TOKEN`, `ES_FILE_TIMEOUT=1h`, `internal_judge_net`, outer `mem_limit`/`pids_limit`, and token wiring).
- **Adversarial Verification & Documentation Refresh**: Run live container builds and 6-category adversarial sandbox tests, publish `docs/audit/go-judge-isolation-review.md`, and refresh stale sections of `README.md`, `AGENTS.md` §6, and `docs/architecture.md`.

## Impact

- Affected specs: `judger-execution`, `service-configuration`, `problem-catalog`.
- Affected backend crates/apps: `rhenium-infra`, `rhenium-judger`, `rhenium-api` (promoting already-locked workspace `reqwest` to `rhenium-api` `[dependencies]`, zero new external crate versions).
- Affected contracts: `contracts/openapi.json` (`87 -> 89` paths, `108 -> 110` operations), `frontend/src/api/generated/schema.d.ts`.
- Affected deploy/docs: `deploy/docker/Dockerfile.{go-judge,judger}`, `deploy/compose.{prod,dev,infra}.yml`, `.env.example`, `docs/adr/0002-*.md`, `docs/audit/go-judge-isolation-review.md`, `README.md`, `AGENTS.md`, `docs/architecture.md`.
