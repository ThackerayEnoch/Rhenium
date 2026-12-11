# Tasks: Implement `rhenium-problem` Core Domain (Group A)

## Batch 1: Primitives, RBAC 34->37, Storage Config & `rhenium-problem` Core Modules

- [x] 1.1 Update shared primitives, RBAC catalog, and storage limits:
  - Add `ErrorCode::{ProblemAlreadyExists, TagNotFound, TagAlreadyExists}` (409/404/409) and unit tests in `backend/crates/rhenium-core/src/error.rs`.
  - Add `StorageConfig::{max_testcase_archive_bytes, max_testcase_uncompressed_bytes}` (100 MiB / 256 MiB defaults, TOML + env `STORAGE_MAX_TESTCASE_ARCHIVE_BYTES` / `STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES`, validation) in `backend/crates/rhenium-infra/src/config.rs`, `storage.rs`, `config/api.example.toml`, and `backend/crates/rhenium-infra/tests/config_loading.rs`.
  - Add `PROBLEM_UPDATE_ALL`, `PROBLEM_TESTCASE_MANAGE_ALL`, `CONTEST_UPDATE_ALL` to `backend/crates/rhenium-auth/src/rbac.rs`, update `db/seed/001_init_rbac_languages.sql` (37 active permissions; `admin`/`problem_editor` `:all` grants; `teacher` retains `tag:manage` without `:all`; `collaborator` read-only on problems with `problem:update` removed), and update `backend/crates/rhenium-auth/src/rbac_tests.rs`.
  - Add `zip = { version = "9.0.5", default-features = false, features = ["deflate"] }` (audit-clean `>= 9.0.5`) to `backend/Cargo.toml`, update `backend/crates/rhenium-problem/Cargo.toml` (drop `ts-rs`, add needed workspace deps, no `rhenium-user`), and verify `cargo deny` & `cargo audit`.
- [x] 1.2 Implement `rhenium-problem` vertical modules (`shared.rs`, `language/`, `tag/`, `problem/`, `testcase/`, `upload/`, `lib.rs`):
  - Implement `language/` (`GET /api/languages` with `RedisKey::AllLanguages`, omitting `compile_command`).
  - Implement `tag/` (`GET /api/tags` + `tag:manage` admin CRUD cleaning `problem_tag` & `issue_tag` on delete + `operation_log`).
  - Implement `problem/` (`optional_auth` public list/detail with `403 ProblemHidden`, admin list/detail/create/update with no DELETE, `PolicyGuard::require_owner_or_permission`, Active Contest Anti-Leak Lock `403 ProblemLockedByActiveContest`, static SPJ validation, atomic `judge_version` bump, `problem_statistics` init, `operation_log`).
  - Implement `testcase/` (list, 64 KiB UTF-8-safe preview, raw stream download, full ZIP export, small-text CRUD `<= 1 MiB`, ZIP batch upload `replace|append` with Zip Slip / Zip Bomb / strict `*.in`+`*.out` pairing, single-case multipart replacement, `FOR UPDATE` serialization + atomic `judge_version` bump + `operation_log`).
  - Implement `upload/` (`POST /api/admin/uploads/problem` under `problem:create` or `problem:update` prefix with UUID disk write and `operation_log` orphan compensation).
  - Add Option A black-box test suite `backend/crates/rhenium-problem/tests/problem_core.rs` covering pure validation, real-tempdir ZIP/preview/export/upload I/O, and offline Axum RBAC/route guards; pass `cargo fmt --check`, targeted `clippy`, and `cargo test`.

## Batch 2: `rhenium-api` Assembly, OpenAPI/TS Contract Sync & Full Verification Gates

- [x] 2.1 Assemble `rhenium-problem` routes and testcase upload body-limit tier in `rhenium-api`:
  - Add `authenticated_testcase_uploads` tier (`storage.max_testcase_archive_bytes() + 256 KiB`) in `backend/apps/rhenium-api/src/main.rs` using `StoragePaths::with_config(&config.storage)?`.
  - Mount all 5 `rhenium-problem` route factories, remove `/api/problem/ping` and `ProblemSummaryDto`, and register all 22 problem-domain operations & DTO schemas in `backend/apps/rhenium-api/src/openapi.rs` (zero dangling `$ref`, zero untyped `Value` schemas).
  - Extend `backend/apps/rhenium-api/src/router_tests.rs` to verify 3-tier body limits (standard JSON vs image upload vs testcase archive upload), route auth/permission guards, and OpenAPI security metadata.
- [x] 2.2 Synchronize contracts and run full workspace verification gates:
  - Run `make sync-contracts` (removing obsolete `contracts/ts/ProblemSummaryDto.ts`, updating `contracts/ts/ErrorCode.ts`, `contracts/openapi.json`, `frontend/src/api/generated/schema.d.ts`).
  - Pass all gates: `make fmt-check`, `make check`, workspace `--all-targets --all-features --locked` Clippy `-D warnings`, offline `cargo deny check all` + `cargo audit`, `make openspec-validate`, and `git diff --check`.
