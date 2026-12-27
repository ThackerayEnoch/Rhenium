## 1. Backend behavior and contract

- [x] 1.1 Return and audit zero counts for empty rejudge batches and cover scope access and missing submissions.
- [x] 1.2 Project clarification avatar URLs and implement the authenticated multipart upload route with authorization recheck and cleanup.
- [x] 1.3 Distinguish legacy session-file permission failures and add sanitized diagnostic logging and regression tests.
- [x] 1.4 Run `make sync-contracts`, review the generated diff, and run `make verify-contracts`.

## 2. Classic frontend

- [x] 2.1 Gate notice administration on `notice:manage` and verify the navigation entry for ordinary users and authorized administrators.
- [x] 2.2 Use zero-count rejudge responses and the clarification avatar and image upload contract in the Classic UI.

## 3. Verification

- [x] 3.1 Run `cargo fmt --manifest-path backend/Cargo.toml --all -- --check`, `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`, and `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-submission -p rhenium-contest -p rhenium-user`.
- [x] 3.2 Run the rejudge and clarification integration tests on a disposable PostgreSQL 18.3 instance with a private Unix socket, then remove the instance.
- [x] 3.3 Run `make openspec-check` and `git diff --check`.
