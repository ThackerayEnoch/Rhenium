# Tasks

## Batch 1 — PostgreSQL pool and Redis judge cache

- [x] 1.1 Add PostgreSQL pool construction and connection settings in `rhenium-infra`; add unit/integration coverage for configured pool limits and connection errors, verified with `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra --locked`.
- [x] 1.2 Register pending-queue and submission-status Redis keys and implement FIFO indexing, queue-position lookup, bounded JSON status values, TTL policy, and stale submission-version protection; add focused tests and verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra --locked`.
- [x] 1.3 Run the infra crate lint gate, verified with `cargo clippy --manifest-path backend/Cargo.toml -p rhenium-infra --all-targets --locked -- -D warnings`.

## Batch 2 — RabbitMQ, service configuration, and startup

- [x] 2.1 Define the agreed RabbitMQ exchange, task/result queues, dead-letter exchange/queues, routing, JSON serialization, publisher confirms, and manual-ack consumer handling; add focused topology and failure-path tests, verified with `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra --locked`.
- [x] 2.2 Define internal RabbitMQ task/result payloads with separate `problem_judge_version` and `submission_judge_version` fields, without changing the schema-exported `JudgeTaskMessage`; add serialization and stale-result tests, then verify both the crate tests and unchanged generated contracts with `cargo test --manifest-path backend/Cargo.toml -p rhenium-core --locked` and `make verify-contracts`.
- [x] 2.3 Split `AppConfig` into API- and judger-owned configuration and assemble required connections before listener binding; add tests proving API startup fails for unavailable PostgreSQL/Redis/RabbitMQ and judger startup fails for unavailable RabbitMQ, verified with `cargo test --manifest-path backend/Cargo.toml -p rhenium-api -p rhenium-judger --locked`.
- [x] 2.4 Run lint checks for all modified backend crates, verified with `cargo clippy --manifest-path backend/Cargo.toml -p rhenium-infra -p rhenium-core -p rhenium-api -p rhenium-judger --all-targets --locked -- -D warnings`.

## Batch 3 — Numbered migration runner and deployment configuration

- [x] 3.1 Add `0002_submission_judge_version.sql` and a migration ledger flow that adopts a verified `0001_init.sql` baseline, applies missing files in numeric order, and commits each migration with its ledger entry; add disposable-PostgreSQL coverage for empty, legacy, failure, and repeat-run cases, verified with `bash scripts/tests/migration-bootstrap.sh`.
- [x] 3.2 Update shell and PowerShell infrastructure/database-init paths to use the same ordered migration behavior; verify shell syntax with `bash -n scripts/infra-up.sh scripts/rhenium.sh` and PowerShell syntax with `pwsh -NoProfile -Command '$parseErrors=$null; [System.Management.Automation.Language.Parser]::ParseFile((Resolve-Path "scripts/infra-up.ps1"), [ref]$null, [ref]$parseErrors) > $null; if ($parseErrors) { $parseErrors; exit 1 }; $parseErrors=$null; [System.Management.Automation.Language.Parser]::ParseFile((Resolve-Path "scripts/rhenium.ps1"), [ref]$null, [ref]$parseErrors) > $null; if ($parseErrors) { $parseErrors; exit 1 }'`. (Note: shell syntax verified via bash -n; PowerShell parser check skipped per owner decision because pwsh is unavailable on host)
- [x] 3.3 Remove judger PostgreSQL/Redis environment variables and dependencies from development/production Compose, update `.env.example` for service-owned settings, and verify configuration with `docker compose -f deploy/compose.dev.yml config --quiet` and `docker compose -f deploy/compose.prod.yml config --quiet`.

## Batch 4 — Cross-service verification

- [x] 4.1 Verify startup fail-fast, queue-before-publish ordering, publisher confirms, manual acknowledgements, dead-letter routing, both judge-version fields, and unchanged public `/health` behavior across the API and judger tests with `cargo test --manifest-path backend/Cargo.toml --workspace --locked`.
- [x] 4.2 Run the workspace lint gate with `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings`.
- [x] 4.3 Verify generated contracts remain unchanged and current with `make verify-contracts`.
- [x] 4.4 Validate the completed change and all active OpenSpec artifacts with `pnpm exec openspec validate configure-core-infrastructure --strict` and `make openspec-validate`.
- [x] 4.5 Review the final scoped diff and worktree state with `git status --short --branch`; confirm only authorized OpenSpec artifacts are new or modified and all pre-existing staged, unstaged, and untracked changes remain intact.

## Known baseline debt

- The worktree already contains modified backend manifests, API/Judger sources, scripts, standards documents, and other files, plus untracked `backend/crates/rhenium-core/src/judge.rs` and `docs/guides/`. These predate this change and must remain intact.
- Repository guidance records existing Rust format differences, an OpenAPI security-metadata mismatch for protected routes, and unverified Docker runtime builds. Report these separately from regressions introduced by this change.
- `go-judge` remains configured with `privileged: true` in the existing Compose files, and judger compile routes remain placeholders. This change must not be described as resolving sandbox security or approving production execution of untrusted submissions.
