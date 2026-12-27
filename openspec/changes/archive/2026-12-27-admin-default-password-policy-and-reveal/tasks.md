# Tasks

## 1. Backend and contracts

- [x] 1.1 Apply the existing password policy to fixed initial passwords and add the guarded, non-cacheable reveal route.
- [x] 1.2 Cover valid and unavailable configurations, successful reveal, authentication, permissions, restricted sessions, and credential-free fixed-mode import and reset.
- [x] 1.3 Run `make sync-contracts` and `make verify-contracts`. Review the OpenAPI and TypeScript diffs.
- [x] 1.4 Run `cargo fmt --manifest-path backend/Cargo.toml --all -- --check`, `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`, and `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-user -p rhenium-api`.
- [x] 1.5 Use disposable PostgreSQL and Redis for `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-user --test admin_bulk -- --ignored` and `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --test part4_admin_users_and_online -- --ignored`. Remove the test services and data when finished.

## 2. Classic dialog

- [x] 2.1 Add the on-demand reveal action with hide and copy controls, transient plaintext, and stale-response suppression.
- [x] 2.2 Add frontend tests for the reveal and reset flows, including cleanup and zero requests when selecting the fixed reset mode. Run `pnpm --dir frontend run check` and `pnpm --dir frontend run test`.

## 3. Specification

- [x] 3.1 Run `make openspec-check` and leave the change active for the remaining dialog work.

OpenSpec reports existing duplicate-requirement archive notices for `restore-classic-admin-monitor-notices` and `restore-classic-admin-users`. Those changes are outside this scope.
