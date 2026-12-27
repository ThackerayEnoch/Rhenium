# Tasks

## 1. Existing-account resolution

- [x] 1.1 Add explicit binding precedence and the normalized username lookup, and recheck role and binding conflicts with the account row locked. Verify local success, account and IP denials, explicit and dangling bindings, and both concurrent conflict checks in PostgreSQL tests.
- [x] 1.2 Preserve atomic MySQL creation and retry account resolution on concurrent uniqueness conflicts. Verify source denials, concurrent on-demand creation, and native registration recovery using the Part B suite.
- [x] 1.3 Refresh the OpenAPI 409 description and run `make sync-contracts` and `make verify-contracts`.

## 2. Verification

- [x] 2.1 Run `cargo fmt --manifest-path backend/Cargo.toml --all -- --check`, `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`, and `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-user`.
- [x] 2.2 Run `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-user --test part_b_keepalive_and_legacy_login -- --ignored` and the other ignored legacy login regressions on private PostgreSQL 18.3. Stop and remove disposable service instances and record results in the delivery report.
- [x] 2.3 Run `make openspec-check` and `git diff --check`, and verify the owner's three excluded files match their original content and Git diffs.

## Workflow follow-up

- Keep this Change active for the final audit.
