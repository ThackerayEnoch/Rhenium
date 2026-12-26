# Tasks

## 1. Role grants and migration

- [x] 1.1 Add migration 0015, update the seed and consolidated files, and verify all 38 permission codes and six role counts in `rhenium-auth`.
- [x] 1.2 Run `bash scripts/tests/system-config-migration.sh` against PostgreSQL 18.3 over a private Unix socket, checking upgrade parity, epochs, outbox, and zero-write replay.

## 2. Administrative authorization

- [x] 2.1 Implement transaction-time role assignment and account editing rules. Verify the pure-policy matrix using `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-user`.
- [x] 2.2 Verify mounted user-account and assignment APIs against isolated PostgreSQL and Redis with `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --test item58_submissions_and_rbac -- --ignored`.
- [x] 2.3 Expose actor-specific `AdminUserDto.can_update` on list, create, import, and update. Verify list and PUT agree for a disabled teacher binding, a single editor, a dual-role editor/teacher, and a read-only actor using the isolated API suite in 2.2. Regenerate and verify contracts using `make sync-contracts` and `make verify-contracts`.

## 3. Historical rejudge

- [x] 3.1 Resolve historical contest metadata and report unavailable languages and testcases before resetting submissions. Verify problem-wide, single-submission, and whole-contest scopes with the isolated `rejudge_batch_live` test suite.

## 4. Classic administration

- [x] 4.1 Match user edit and assignment controls to the revised permissions and expose the contest statistics and staff clarification indicator through existing API fields. Verify focused classic frontend tests in the parallel frontend work.
- [x] 4.2 Consume `AdminUserDto.can_update` in Classic edit, password reset, and account enable/disable controls and verify the focused frontend tests in the parallel frontend work.

## 5. Verification

- [x] 5.1 Run `cargo fmt --manifest-path backend/Cargo.toml --all -- --check`, `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`, `make verify-contracts`, `make openspec-check`, and `git diff --check`. Record unavailable checks and any baseline failures.

The full `make check` run reaches the frontend test step and reports two application shell failures in `frontend/src/app/App.test.ts`. Both also reproduce from HEAD `b3e3f2c` in a separate source directory. The focused Classic tests pass.

The audit follow-up passed the five isolated API tests, including same-rank editor targets with and without a disabled teacher binding, the dual-role actor, a reader without update permission, and create/import response projection. Contract sync and verification passed. Frontend consumption is tracked in 4.2.
