# Design: `rhenium-problem` Core Domain (Group A)

## 1. Context & Architectural Boundaries

`rhenium-problem` owns the problem bank domain against existing tables in `db/migrations/0001_init.sql`: `problem`, `problem_case`, `problem_statistics`, `language`, `problem_language`, `tag`, `problem_tag` (plus read-only join to `contest`/`contest_problem` for the Active Contest Anti-Leak Lock, cleanup of `issue_tag` on tag deletion, and append-only `operation_log` audit writes).

Key boundary rules:
- **Zero dependency on `rhenium-user`**: `rhenium-problem` depends only on `rhenium-core`, `rhenium-infra`, `rhenium-auth`, and workspace libraries. Admin `operation_log` insertion uses a small local helper in `rhenium-problem/src/shared.rs`. Problem image reads continue to be served by the existing generic `GET /api/uploads/{category}/{filename}` endpoint (`UploadCategory::Problem`).
- **Vertical feature directories (no monolithic `dto.rs`)**:
  ```
  backend/crates/rhenium-problem/src/
  ├── lib.rs            # Public route factories only; no business SQL
  ├── shared.rs         # EmptyResponse, gated_permission*, record_admin_operation, escape_like_pattern, validation helpers
  ├── language/         # mod.rs, service.rs, dto.rs
  ├── tag/              # mod.rs, service.rs, dto.rs
  ├── problem/          # mod.rs, service.rs, dto.rs
  ├── testcase/         # mod.rs, service.rs, dto.rs
  └── upload/           # mod.rs, service.rs, dto.rs
  ```
- **No `ts-rs` on HTTP DTOs**: Drop `ts-rs` from `rhenium-problem/Cargo.toml`; remove `ProblemSummaryDto` and `contracts/ts/ProblemSummaryDto.ts`. All HTTP contracts flow exclusively from `utoipa` -> `contracts/openapi.json` -> `frontend/src/api/generated/schema.d.ts`.

## 2. Decisions

### D1. RBAC `:all` Scope Redesign (34 → 37 Permissions)
- Add three symmetric constants to `rhenium-auth::perm` and `db/seed/001_init_rbac_languages.sql`:
  - `PROBLEM_UPDATE_ALL = "problem:update:all"`
  - `PROBLEM_TESTCASE_MANAGE_ALL = "problem:testcase:manage:all"`
  - `CONTEST_UPDATE_ALL = "contest:update:all"`
- Role matrix:
  - `sysadmin`: full bypass (all 37).
  - `admin`: retains prior set + gains the 3 new `:all` codes.
  - `problem_editor`: `problem:view`, `problem:view:all`, `problem:create`, `problem:update`, `problem:update:all`, `problem:testcase:manage`, `problem:testcase:manage:all`, `tag:manage`, `notice:view`, `issue:view:all`.
  - `teacher`: retains `problem:update` (own), `problem:testcase:manage` (own), `tag:manage`, `contest:update` (own); does **not** hold `:all` update/testcase/contest codes.
  - `collaborator`: **remove `problem:update`**; retains read-only `problem:view` and `problem:view:all` on problems (plus existing contest/submission/notice/issue grants).
  - `user`: unchanged (`problem:view` only).
- Route-level + service-level double guard:
  - `PUT /api/admin/problems/{id}`: route middleware `require_permission_prefix_middleware(perm::PROBLEM_UPDATE)` + service `PolicyGuard::require_owner_or_permission(&actor, problem.created_by, perm::PROBLEM_UPDATE_ALL)`.
  - All `/api/admin/problems/{id}/testcases*` endpoints: route middleware `require_permission_prefix_middleware(perm::PROBLEM_TESTCASE_MANAGE)` + service `PolicyGuard::require_owner_or_permission(&actor, problem.created_by, perm::PROBLEM_TESTCASE_MANAGE_ALL)`.
  - `POST /api/admin/uploads/problem`: custom route middleware permitting `has_permission(PROBLEM_CREATE) || has_permission_prefix(PROBLEM_UPDATE)`.

### D2. Router Tiers & Independent Testcase Upload Body Limit
`rhenium-api` extends `RouteTiers` with `authenticated_testcase_uploads: Option<Router<S>>`:
- `public`, `optional_auth`, `authenticated`, `admin_monitor` remain capped at `http.max_body_bytes` (default `2 MiB`).
- `authenticated_uploads` remains capped at `storage.max_image_bytes + 256 KiB` (default `10 MiB + 256 KiB`) and mounts `POST /api/admin/uploads/problem`.
- `authenticated_testcase_uploads` applies `require_auth_middleware` and `with_body_limit(storage.max_testcase_archive_bytes + 256 KiB)` (default `100 MiB + 256 KiB`) and mounts `POST /api/admin/problems/{id}/testcases/upload` and `PUT /api/admin/problems/{id}/testcases/{case_id}/files`.

`rhenium-problem` exposes 5 narrow `FromRef` route factories:
1. `public_routes<S>()` (`PgPool`, `CacheClient`) -> mounted at `/api` (`/languages`, `/tags`).
2. `problem_optional_routes<S>()` (`PgPool`) -> mounted at `/api` in `optional_auth` (`/problems`, `/problems/{id}`).
3. `admin_routes<S>()` (`PgPool`, `CacheClient`, `StoragePaths`) -> mounted at `/api/admin` in `authenticated` (`/tags*`, `/problems*`, `/problems/{id}/testcases*` excluding large uploads).
4. `upload_authenticated_routes<S>()` (`PgPool`, `StoragePaths`) -> mounted at `/api` in `authenticated_uploads` (`/admin/uploads/problem`).
5. `testcase_upload_routes<S>()` (`PgPool`, `StoragePaths`) -> mounted at `/api` in `authenticated_testcase_uploads` (`/admin/problems/{id}/testcases/upload`, `/admin/problems/{id}/testcases/{case_id}/files`).

### D3. Problem Visibility, Active Contest Lock, SPJ Validation & `judge_version`
- **Public catalog (`GET /api/problems`)**:
  - Anonymous or non-`problem:view:all` callers see `visibility = 1` only (any `visibility = 2` filter parameter is ignored or restricted to `1` for unauthorized callers—specifically, non-privileged callers always filter `visibility = 1`).
  - Callers with `problem:view:all` see all visibilities or optional explicit `visibility` filter (`1` or `2`).
  - Supports `page` (>=1), `page_size` (1..=100, default 20), `keyword` (escaped `ILIKE` on `display_id` or `title`), `tag_id` (`EXISTS` on `problem_tag`).
  - Joins `problem_statistics` (`COALESCE(..., 0)`) and attaches enabled tags.
- **Public detail (`GET /api/problems/{id}`)**:
  - Missing row -> `404 ProblemNotFound`.
  - `visibility = 2` and caller lacks `problem:view:all` -> **`403 ProblemHidden`**.
  - Never returns `spj_code` or `spj_language` in public `ProblemDetailDto`; returns allowed enabled `languages` without `compile_command`.
- **Active Contest Anti-Leak Lock (`PUT /api/admin/problems/{id}`)**:
  - Inside `SELECT ... FROM problem WHERE id = $1 FOR UPDATE`, if `existing.visibility == 2 && next_visibility == 1`:
    ```sql
    SELECT EXISTS(
        SELECT 1
        FROM contest_problem cp
        JOIN contest c ON c.id = cp.contest_id
        WHERE cp.problem_id = $1
          AND c.is_visible = TRUE
          AND c.end_time > NOW()
    )
    ```
  - If `true`, abort transaction and return **`403 ProblemLockedByActiveContest`**.
  - Editing statement, limits, SPJ, or testcases while linked to an active contest remains allowed (and bumps `judge_version` as appropriate).
- **SPJ / Interactive Static Validation**:
  - `judge_mode` must be `"default"`, `"spj"`, or `"interactive"`.
  - When `"default"`, persist `spj_code = NULL` and `spj_language = NULL`.
  - When `"spj"` or `"interactive"`, require non-empty `spj_code` (<= 65536 bytes, no NUL) and `spj_language` matching an existing `language` row with `is_enabled = TRUE AND is_spj = TRUE`; otherwise return `400 ValidationFailed`.
- **Input Limits & Examples**:
  - `title`: trimmed non-empty, `<= 128` chars (matching `problem.title VARCHAR(128)`), no NUL.
  - `display_id`: optional trimmed `<= 32` ASCII `[A-Za-z0-9_-]`; empty string normalized to `None`; unique constraint violation maps to `409 ProblemAlreadyExists`.
  - `spj_language`: when present, `<= 16` chars (matching `problem.spj_language VARCHAR(16)`) and must match an enabled `is_spj = TRUE` language.
  - `time_limit_ms`: `100..=30000`; `memory_limit_mb`: `16..=2048`; `stack_limit_mb`: `16..=2048`.
  - `examples`: JSON array (`<= 20` items) of typed `ProblemExampleDto { input: String, output: String }` (each field `<= 65536` bytes, no NUL).
  - `language_ids`: non-empty deduplicated list (`<= 50`), every ID must exist in `language` with `is_enabled = TRUE` (else `400 SubmissionLanguageUnsupported`).
  - `tag_ids`: deduplicated list (`<= 20`), every ID must exist in `tag` (else `400 ValidationFailed`).
- **Atomic `judge_version` Increment**:
  - `POST /api/admin/problems`: starts at `judge_version = 1`, inserts `problem` + `problem_statistics` + `problem_tag` + `problem_language` + `operation_log` in one transaction.
  - `PUT /api/admin/problems/{id}`: increments `judge_version = judge_version + 1` in the same transaction iff any of `{judge_mode, spj_code, spj_language, time_limit_ms, memory_limit_mb, stack_limit_mb, remove_end_blank}` or the sorted `language_ids` set changed.
  - Every testcase mutation (`POST`, `PUT`, `PUT /files`, `DELETE`, `POST /upload`) locks the `problem` row `FOR UPDATE` and increments `judge_version = judge_version + 1` in the same transaction.

### D4. Testcase Storage, Multi-Channel Large-File UX & ZIP Security
- **Storage layout**: `<data_dir>/judge/testcase/problem_<id>/<filename>`. Never cache testcase file bytes in Redis.
- **Constants**:
  - `TESTCASE_PREVIEW_MAX_BYTES = 64 * 1024` (64 KiB)
  - `TESTCASE_INLINE_MAX_BYTES = 1024 * 1024` (1 MiB per file on JSON text endpoints)
  - `TESTCASE_ZIP_MAX_ENTRIES = 1000` (max 500 pairs)
- **Preview (`GET /api/admin/problems/{id}/testcases/{case_id}`)**:
  - Reads at most `64 KiB + 4` bytes from disk (never loads multi-MB files into RAM), computes exact byte size from `fs::metadata`, trims to a valid UTF-8 boundary (using lossy UTF-8 fallback if binary/non-UTF-8), sets `input_truncated` / `output_truncated`.
- **Download & Export**:
  - `GET /api/admin/problems/{id}/testcases/{case_id}/download?side=in|out`: resolves via `resolve_existing_file_within`, returns raw bytes with `Content-Type: application/octet-stream`, `Content-Disposition: attachment; filename="<safe_name>"`, `X-Content-Type-Options: nosniff`. Missing row or file -> `404 ProblemTestcaseMissing`.
  - `GET /api/admin/problems/{id}/testcases/export`: packages all DB-indexed testcase files for `problem_id` into an in-memory/temp ZIP archive (using `zip::ZipWriter` with `Deflated`) and returns `Content-Type: application/zip`, `Content-Disposition: attachment; filename="problem_<id>_testcases.zip"`, `X-Content-Type-Options: nosniff`. If problem has 0 testcases -> `404 ProblemTestcaseMissing`.
- **Small Text CRUD**:
  - `POST /api/admin/problems/{id}/testcases`: accepts `input_content`, `output_content` (each `<= 1 MiB`), optional `input_file` / `output_file` (defaulting to `<stem>.in` / `<stem>.out` or validated safe ASCII filenames `<= 64` chars matching `problem_case` `VARCHAR(64)` and ending `.in` / `.out`), `sort_order`, `is_enabled`. Writes files atomically via temp file + rename inside `problem_<id>/` (rejecting filename collision with existing active cases or overwriting safely when explicitly replacing via `PUT`), inserts `problem_case`, bumps `judge_version`, writes `operation_log`.
  - `PUT /api/admin/problems/{id}/testcases/{case_id}`: updates `sort_order`, `is_enabled`, and/or optional `input_content`/`output_content` (`<= 1 MiB`), bumps `judge_version`, writes `operation_log`.
  - `DELETE /api/admin/problems/{id}/testcases/{case_id}`: deletes `problem_case` row, bumps `judge_version`, writes `operation_log`, best-effort removes unreferenced disk files after commit.
- **ZIP Batch Upload (`POST /api/admin/problems/{id}/testcases/upload?mode=replace|append`)**:
  - Validates multipart `file` size `<= storage.max_testcase_archive_bytes()` (default 100 MiB).
  - Opens archive with `zip::ZipArchive` (pure Rust `deflate` only):
    - Rejects encrypted entries, symlinks (Unix mode `0o120000`), directory traversal / absolute paths / drive letters / NUL via `validate_archive_entry_path`.
    - Ignores macOS metadata (`__MACOSX/...`, `.DS_Store`) and directory entries.
    - Allows either flat root files (`1.in`, `1.out`) OR a single shared top-level wrapper folder (`data/1.in`, `data/1.out`) stripped to basenames; rejects deeper nested paths or duplicate basenames.
    - Enforces `entry_count <= 1000`, validates every basename with `validate_safe_filename` and `.in`/`.out` suffix, enforces strict 1-to-1 stem pairing (zero unpaired files, at least 1 pair).
    - Reads each entry with bounded streaming (`std::io::Read::take`) tracking **actual decompressed bytes** (not trusting ZIP header size!) and aborting immediately with `400 ProblemTestcaseInvalid` if cumulative uncompressed bytes exceed `storage.max_testcase_uncompressed_bytes()`.
  - Stages extracted files into `<tmp_dir>/tc_<uuid>/` before moving into `problem_<id>/`; in `append` mode rejects basename conflicts with existing `problem_case` files (`400 ProblemTestcaseInvalid`); in `replace` mode replaces `problem_case` rows in the DB transaction and cleans stale files after commit. Always bumps `problem.judge_version` and writes `operation_log`.
- **Single-Case Multipart Replacement (`PUT /api/admin/problems/{id}/testcases/{case_id}/files`)**:
  - Accepts multipart fields `input_file` and/or `output_file` (at least one required; combined size `<= storage.max_testcase_archive_bytes()`), writes atomically to the existing case's filenames via temp file + rename, updates `problem_case.updated_at`, bumps `judge_version`, writes `operation_log`.

### D5. Language & Tag Catalogs
- `GET /api/languages`: reads `RedisKey::AllLanguages` (`rhenium:problem:languages:all`, TTL 300s jittered); on miss loads `SELECT id, name, description, starter_code, is_spj, sort_order FROM language WHERE is_enabled = TRUE ORDER BY sort_order ASC, id ASC`. `compile_command` is NEVER selected or serialized.
- `GET /api/tags`: returns enabled tags (`id`, `name`, `color`, `description`), optional escaped `ILIKE` `keyword`.
- Admin `/api/admin/tags` (`tag:manage`): list all (incl. `is_enabled`), create, update, delete. `name` trimmed non-empty `<= 32` chars (no NUL); `color` exact `#RRGGBB` 7-char hex; `description` optional `<= 128` chars. Unique `name` conflict -> `409 TagAlreadyExists`. Delete cleans `problem_tag` and `issue_tag` in the same transaction + `operation_log`.

### D6. Endpoint Inventory (22 Operations)
| # | Tier | Method | Path | Guard |
| --- | --- | --- | --- | --- |
| 1 | public | GET | `/api/languages` | none |
| 2 | public | GET | `/api/tags` | none |
| 3 | optional_auth | GET | `/api/problems` | `OptionalUser` (hidden filtered unless `problem:view:all`) |
| 4 | optional_auth | GET | `/api/problems/{id}` | `OptionalUser` (`visibility=2` -> 403 `ProblemHidden` without `problem:view:all`) |
| 5 | authenticated | GET | `/api/admin/tags` | `tag:manage` |
| 6 | authenticated | POST | `/api/admin/tags` | `tag:manage` |
| 7 | authenticated | PUT | `/api/admin/tags/{id}` | `tag:manage` |
| 8 | authenticated | DELETE | `/api/admin/tags/{id}` | `tag:manage` |
| 9 | authenticated | GET | `/api/admin/problems` | `problem:view:all` |
| 10 | authenticated | GET | `/api/admin/problems/{id}` | `problem:view:all` |
| 11 | authenticated | POST | `/api/admin/problems` | `problem:create` |
| 12 | authenticated | PUT | `/api/admin/problems/{id}` | prefix `problem:update` + owner or `problem:update:all` |
| 13 | authenticated | GET | `/api/admin/problems/{id}/testcases` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 14 | authenticated | GET | `/api/admin/problems/{id}/testcases/{case_id}` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 15 | authenticated | GET | `/api/admin/problems/{id}/testcases/{case_id}/download` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 16 | authenticated | GET | `/api/admin/problems/{id}/testcases/export` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 17 | authenticated | POST | `/api/admin/problems/{id}/testcases` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 18 | authenticated | PUT | `/api/admin/problems/{id}/testcases/{case_id}` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 19 | authenticated | DELETE | `/api/admin/problems/{id}/testcases/{case_id}` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 20 | authenticated_uploads | POST | `/api/admin/uploads/problem` | `problem:create` OR prefix `problem:update` |
| 21 | authenticated_testcase_uploads | POST | `/api/admin/problems/{id}/testcases/upload` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |
| 22 | authenticated_testcase_uploads | PUT | `/api/admin/problems/{id}/testcases/{case_id}/files` | prefix `problem:testcase:manage` + owner or `problem:testcase:manage:all` |

## 3. Pre-Agreed Testing Seams (Option A Layout)

- **Inline unit tests (<= 150 lines)**:
  - `rhenium-core/src/error.rs`: verify HTTP status mappings for `ProblemAlreadyExists` (409), `TagNotFound` (404), `TagAlreadyExists` (409).
  - `rhenium-infra/src/config.rs` / `tests/config_loading.rs`: TOML + env override + validation (`max_testcase_uncompressed_bytes >= max_testcase_archive_bytes`, >0).
  - `rhenium-auth/src/rbac_tests.rs`: 37-permission anti-drift check against `db/seed/001_init_rbac_languages.sql`, `collaborator` read-only check, `teacher` vs `problem_editor`/`admin` `:all` check.
- **Pure logic & real-filesystem black-box tests (`backend/crates/rhenium-problem/tests/problem_core.rs`)**:
  - Tag validation (hex color, NUL, length), problem request validation (limits, display_id, SPJ/interactive language rules, examples bounds, `judge_version` change detection predicate).
  - Real-tempdir ZIP extraction seam: valid flat & single-wrapper ZIPs, `__MACOSX` ignore, Zip Slip (`../`), absolute path, symlink, unpaired `.in`/`.out`, empty ZIP, entry count cap, Zip Bomb actual decompressed byte limit, 64 KiB UTF-8-safe preview truncation, ZIP export round-trip, problem image upload UUID write & cleanup.
  - Offline Axum `oneshot` route guard tests: unauthenticated 401, wrong-permission 403 (`collaborator` rejected on `PUT /api/admin/problems/{id}` & testcase routes; `teacher` passes route prefix middleware; `problem:create` passes `/api/admin/uploads/problem`), and no `DELETE /api/admin/problems/{id}` route (405/404).
- **API Assembly & Body-Limit Tests (`backend/apps/rhenium-api/src/router_tests.rs`)**:
  - Standard tier rejects payload > `http.max_body_bytes` (413), image upload tier accepts up to `storage.max_image_bytes + 256 KiB` and rejects above (413), testcase upload tier accepts up to `storage.max_testcase_archive_bytes + 256 KiB` and rejects above (413).
  - OpenAPI completeness: 0 dangling `$ref`, 0 untyped `Value` schema, `security` metadata matches runtime tier (`public`, `optional_auth`, `authenticated`, upload tiers), `/api/problem/ping` absent.

## 4. Risks / Trade-offs

- **Offline `cargo deny` / `cargo audit` with new `zip` crate**: `zip` is not yet in `~/.cargo/registry/cache`, so Batch 1 requires a single crates.io resolution for `zip` (`default-features = false, features = ["deflate"]`). `backend/deny.toml` already allows MIT/Apache-2.0/BSD/Zlib; if `zip` introduces a duplicate transitive version warning, evaluate cleanly before touching `deny.toml` (only with explicit justification and approval).
- **Live PostgreSQL integration**: Offline test suites cover all validation, ZIP/filesystem I/O, RBAC middleware, and body-limit seams without a running PG/Redis instance; live SQL execution remains verified against PostgreSQL 16 in the integration environment.
