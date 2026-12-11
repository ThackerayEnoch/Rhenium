# Proposal: Implement `rhenium-problem` Core Domain (Group A)

## Why

With platform infrastructure (Step 1), authentication/RBAC/configuration (Step 2), and the complete `rhenium-user` domain (Step 3 Groups A & B) delivered, Rhenium needs its core problem bank domain (`rhenium-problem`) to replace the legacy Java `problem-service` before contest and submission judging domains can be built.

The legacy service mixed third-party import parsers, unguarded file operations, Remote Judge remnants, and coarse `problem:update` permissions. Refactoring into Rhenium requires:
1. Clean vertical feature slices inside `rhenium-problem` (`language/`, `tag/`, `problem/`, `testcase/`, `upload/`) with zero dependency on `rhenium-user`.
2. Strict permanent invariants: **no problem deletion anywhere** (hide via `visibility = 2`), **no testcase file bytes in Redis** (local disk + atomic `problem.judge_version` bump), and **no `compile_command` exposure** on public language APIs.
3. Large-testcase ergonomics (64 KiB UTF-8-safe preview, streaming single-file download & full ZIP export, small-text form CRUD + ZIP batch upload + single-case multipart file replacement) backed by dedicated testcase upload body limits and Zip Slip / Zip Bomb protection.
4. Symmetric RBAC `:all` scope permissions (`problem:update:all`, `problem:testcase:manage:all`, `contest:update:all`) so `teacher` edits only own problems/testcases while `problem_editor`/`admin` edit all and `collaborator` is strictly read-only on problems.

## What Changes

- **RBAC Permission Redesign (34 → 37 active permissions, zero DB migration)**:
  - Add `problem:update:all`, `problem:testcase:manage:all`, and `contest:update:all` to `rhenium-auth::perm` and `db/seed/001_init_rbac_languages.sql`.
  - Grant `:all` scopes to `admin` and `problem_editor` (problem/testcase `:all` for `problem_editor`); keep `teacher` scoped to own problems/testcases while retaining `tag:manage`; restrict `collaborator` to read-only `problem:view:all` (remove `problem:update`).
- **Core Error Codes & Storage Configuration**:
  - Add `ErrorCode::ProblemAlreadyExists` (409), `ErrorCode::TagNotFound` (404), and `ErrorCode::TagAlreadyExists` (409) in `rhenium-core`.
  - Externalize `[storage].max_testcase_archive_bytes` (default 100 MiB, env `STORAGE_MAX_TESTCASE_ARCHIVE_BYTES`) and `[storage].max_testcase_uncompressed_bytes` (default 256 MiB, env `STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES`) in `rhenium-infra` and `config/api.example.toml`.
  - Add `zip` (`default-features = false, features = ["deflate"]`, MIT) to workspace dependencies (requires resolving/fetching `zip` into `backend/Cargo.lock` and passing `cargo deny` & `cargo audit`).
- **`rhenium-problem` Domain Implementation (22 REST operations)**:
  - `language/`: public read-only `GET /api/languages` (cached via `RedisKey::AllLanguages`, omitting `compile_command`).
  - `tag/`: public `GET /api/tags` + `tag:manage` admin CRUD (`/api/admin/tags`, deleting cleans `problem_tag` and `issue_tag` bindings).
  - `problem/`: `optional_auth` public catalog/detail (`GET /api/problems`, `GET /api/problems/{id}` returning `403 ProblemHidden` on unauthorized hidden access) + admin list/detail/create/update (`/api/admin/problems`, no DELETE), Active Contest Anti-Leak Lock (`403 ProblemLockedByActiveContest`), static SPJ/interactive validation against `language.is_spj`, and atomic `judge_version` increment.
  - `testcase/`: admin list, 64 KiB preview, raw single-file download, full ZIP export, small-text create/update/delete, ZIP batch upload (`replace` | `append`), and single-case multipart file replacement—all serialized per problem with `FOR UPDATE`, atomic `judge_version` bump, and `operation_log`.
  - `upload/`: `POST /api/admin/uploads/problem` under `authenticated_uploads` storing UUID images in `upload/problem/` served by existing `GET /api/uploads/problem/{filename}`.
- **API Assembly & Contract Cleanup**:
  - Add `authenticated_testcase_uploads` body-limit tier (`storage.max_testcase_archive_bytes + 256 KiB`) in `rhenium-api` without relaxing standard 2 MiB JSON or 10 MiB image upload limits.
  - Remove legacy `/api/problem/ping`, `ProblemSummaryDto`, `contracts/ts/ProblemSummaryDto.ts`, and `ts-rs` from `rhenium-problem`.
  - Synchronize `contracts/openapi.json`, `contracts/ts/ErrorCode.ts`, and `frontend/src/api/generated/schema.d.ts`.

## Out of Scope (Explicitly Deferred)

- **Step 4 Group B**: Third-party problem importers (`import-fps`, `import-hydro`, `import-qdu`).
- **Remote Judge & Language Write APIs**: Permanently dropped; languages remain curated by DB seed/migrations.
- **SPJ Live Compilation**: Calling `rhenium-judger` `/internal/compile-*` is deferred until Step 6 judging integration (Step 4 performs static validation & persistence only).
- **Problem Deletion**: Permanently prohibited by platform invariant.

## Capabilities

### New Capabilities
- `problem-catalog`: Public/admin problem lifecycle, visibility guard (`403 ProblemHidden`), active-contest anti-leak lock (`403 ProblemLockedByActiveContest`), static SPJ validation, atomic `judge_version` management, and problem statement image upload.
- `problem-testcases`: Local-disk testcase metadata/preview/download/export, small-text CRUD, safe ZIP batch extraction (Zip Slip & Zip Bomb bounded), and single-case multipart replacement with atomic `judge_version` bump.
- `problem-tags-and-languages`: Public read-only language catalog (without `compile_command`) and public/admin tag catalog CRUD.

### Modified Capabilities
- `rbac-authorization`: Expand active permission catalog from 34 to 37 codes with `:all` update/testcase/contest scopes and restrict `collaborator` to read-only problem visibility.
- `service-configuration`: Add `[storage].max_testcase_archive_bytes` and `[storage].max_testcase_uncompressed_bytes` with TOML/env loading and validation.
- `api-semantics`: Add `ProblemAlreadyExists`, `TagNotFound`, and `TagAlreadyExists` error codes, add dedicated testcase upload body-limit tier, and replace legacy `/api/problem/ping` with real problem domain routes.

## Impact

- Affected crates: `rhenium-core`, `rhenium-infra`, `rhenium-auth`, `rhenium-problem`, `rhenium-api`.
- Affected config & seed: `config/api.example.toml`, `db/seed/001_init_rbac_languages.sql` (idempotent seed update; no new DB migration).
- Affected contracts: `contracts/openapi.json` (51 → 72 operations), `contracts/ts/ErrorCode.ts`, removal of `contracts/ts/ProblemSummaryDto.ts`, `frontend/src/api/generated/schema.d.ts`.
- Affected dependencies: adds pure-Rust `zip` (`deflate` only) to `backend/Cargo.toml` and `backend/Cargo.lock`; requires `cargo deny` & `cargo audit` verification.
