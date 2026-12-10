# Tasks

## 1. Core/Infra Primitives & `rhenium-user` Group B Vertical Slices (`notice/`, `issue/`, `config/`, `upload/`)

- [x] 1.1 Add `ErrorCode::ConfigNotFound` (404) and `ErrorCode::NoticeAlreadyExists` (409) in `backend/crates/rhenium-core/src/error.rs` with status test coverage; add `UploadCategory::Avatar` (`upload/avatar`) to `backend/crates/rhenium-infra/src/storage.rs` (`ensure_base_dirs`, `parse`, `as_dir_name`) and update `storage_tests.rs`; add workspace-existing `tokio` and `uuid` dependencies to `backend/crates/rhenium-user/Cargo.toml` and update only `rhenium-user` edges in `backend/Cargo.lock`.
- [x] 1.2 Implement vertical sub-modules `notice/`, `issue/`, `config/`, and `upload/` under `backend/crates/rhenium-user/src/` (each with `mod.rs`, `service.rs`, `dto.rs`, no monolithic `dto.rs`, no `#[ts(export)]` on HTTP DTOs) and export route factories from `backend/crates/rhenium-user/src/lib.rs`, with Option A unit and black-box tests (`tests/user_group_b.rs` covering pure validators, visibility/authorization predicates, temp-dir multipart upload & safe file serving, and offline router permission tests); verify with targeted `cargo fmt`, `cargo test -p rhenium-core -p rhenium-infra -p rhenium-user --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, and `cargo check --workspace --locked`.

## 2. `rhenium-api` Four-Tier + Upload Body-Limit Wiring, OpenAPI, Contract Sync & Full Gates

- [x] 2.1 Refactor body-limit wiring in `backend/apps/rhenium-api/src/http.rs` (`apply_http_governance_without_body_limit`) and `backend/apps/rhenium-api/src/main.rs` (`RouteTiers.authenticated_uploads` + `optional_auth` mounting for `/api/issues`, public `/api/notices`, `/api/system/config`, `/api/uploads`, authenticated `/api/issues` writes, `/api/users/me/avatar`, `/api/uploads/issue`, `/api/admin/uploads/site`, and admin routes), keeping standard JSON endpoints capped at `http.max_body_bytes` while upload routes honor `storage.max_image_bytes + 256 KiB`.
- [x] 2.2 Register all 20 Group B paths and DTO schemas in `backend/apps/rhenium-api/src/openapi.rs` (verifying public vs `optional_auth` vs `bearer_auth`/`cookie_auth` security annotations), add offline `oneshot` tests in `backend/apps/rhenium-api/src/router_tests.rs` covering `optional_auth`, upload body-limit separation, and Group B admin permission enforcement, and run `make sync-contracts` to update `contracts/openapi.json`, `contracts/ts/ErrorCode.ts`, and `frontend/src/api/generated/schema.d.ts`.
- [x] 2.3 Verify Option A inline `#[cfg(test)] <= 150` lines and run full repository quality & security gates:
  - `make fmt-check`
  - `make check`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings`
  - Offline `cargo deny` & `cargo audit` (because `Cargo.lock` added workspace edges `tokio`/`uuid` to `rhenium-user`; state exact advisory snapshot revision)
  - `make openspec-validate`
  - `git diff --check`
  Report unchanged known baseline debt honestly (`go-judge` `privileged: true` and dev `5050:5050`, unauthenticated `rhenium-judger` `/internal/compile-*`, live PostgreSQL/Redis/Docker runtime not executed offline, `JudgeTaskMessage` remaining in OpenAPI schemas).

## Workflow follow-up

- Complete scoped dual-axis `/code-review` (Standards + Spec) with `APPROVE` on Batch 1 and Batch 2.
- Sync delta specs and archive `implement-user-domain-group-b` after explicit Owner approval.
- Run `make openspec-validate` and `make openspec-archived` after archiving.
