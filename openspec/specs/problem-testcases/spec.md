# problem-testcases Specification

## Purpose

Define local-disk testcase management, large-file preview/download/export channels, small-text CRUD, safe ZIP batch extraction, single-case multipart replacement, and atomic `judge_version` invalidation without caching testcase bytes in Redis.

## Requirements

### Requirement: Testcase storage stays on local disk with ownership-guarded access and atomic judge_version bumps
All `/api/admin/problems/{id}/testcases*` endpoints MUST require `problem:testcase:manage` prefix middleware plus `PolicyGuard::require_owner_or_permission` against `problem:testcase:manage:all`. Testcase file bytes MUST stay under `<data_dir>/judge/testcase/problem_<id>/` without Redis byte caching. Every mutation (create, update, replace, upload, reorder, delete) MUST lock `problem` `FOR UPDATE`, bump `problem.judge_version`, and record `operation_log`.

#### Scenario: Unauthorized collaborator requests problem testcases
- **WHEN** a `collaborator` without `problem:testcase:manage` requests `GET /api/admin/problems/{id}/testcases` or `PUT /api/admin/problems/{id}/testcases/reorder`
- **THEN** the route middleware rejects the request with HTTP 403 `ErrorCode::PermForbidden`

#### Scenario: Testcase mutation bumps problem.judge_version atomically
- **WHEN** an authorized user creates, updates, replaces, uploads, reorders, or deletes a testcase for a problem
- **THEN** `problem.judge_version` increments by 1 and an `operation_log` record is committed in the same transaction

### Requirement: Multi-channel testcase read supports bounded 64 KiB preview, raw download, and ZIP export
`GET /api/admin/problems/{id}/testcases/{case_id}` MUST return metadata with exact byte sizes and a UTF-8-safe preview bounded to 64 KiB per file plus truncation flags. `GET /api/admin/problems/{id}/testcases/{case_id}/download?side=in|out` MUST return raw file bytes with `attachment` disposition and `nosniff`. `GET /api/admin/problems/{id}/testcases/export` MUST return a ZIP archive of all problem testcase files (`404 ProblemTestcaseMissing` if none).

#### Scenario: Large testcase preview truncates cleanly at 64 KiB
- **WHEN** an admin previews a testcase whose `.in` file exceeds 64 KiB
- **THEN** the response reports the full `input_size_bytes`, returns valid UTF-8 preview text capped at 64 KiB, and sets `input_truncated = true`

#### Scenario: Single-side raw download enforces safe path containment
- **WHEN** an authorized user requests `GET /api/admin/problems/{id}/testcases/{case_id}/download?side=out`
- **THEN** the file is resolved within `problem_<id>/` and returned with `application/octet-stream`, `Content-Disposition: attachment`, and `X-Content-Type-Options: nosniff`

### Requirement: Dual-channel testcase writes separate small JSON edits from large multipart and ZIP uploads
`POST /api/admin/problems/{id}/testcases` and `PUT /api/admin/problems/{id}/testcases/{case_id}` MUST bound inline text payloads to 1 MiB per file. `POST /api/admin/problems/{id}/testcases/upload?mode=replace|append` and `PUT /api/admin/problems/{id}/testcases/{case_id}/files` MUST run in `authenticated_testcase_uploads` bounded by `storage.max_testcase_archive_bytes`.

#### Scenario: Oversized inline text testcase is rejected
- **WHEN** a client sends more than 1 MiB in `input_content` to `POST /api/admin/problems/{id}/testcases`
- **THEN** the API rejects the payload with HTTP 400 `ErrorCode::ValidationFailed`

#### Scenario: Single-case multipart file replacement updates large files on disk
- **WHEN** an authorized user sends `input_file` and/or `output_file` parts to `PUT /api/admin/problems/{id}/testcases/{case_id}/files`
- **THEN** the files replace disk contents safely, `problem.judge_version` increments, and `operation_log` is recorded

### Requirement: ZIP batch testcase upload enforces Zip Slip, Zip Bomb, entry count, and strict `.in`/`.out` pairing
ZIP uploads MUST reject encrypted entries, symlinks, path traversal, deeper nested directories, >1000 entries, unpaired `.in`/`.out` stems, empty archives, or decompressed bytes exceeding `storage.max_testcase_uncompressed_bytes` with HTTP 400 `ProblemTestcaseInvalid` (or `FilePathInvalid`), ignore `__MACOSX/`/`.DS_Store`, unwrap one root folder, and assign `sort_order` by deterministic overflow-safe natural numeric stem order.

#### Scenario: Zip Slip or Zip Bomb archive is rejected before mutating database state
- **WHEN** a ZIP archive contains a `../evil.in` entry or expands past `storage.max_testcase_uncompressed_bytes`
- **THEN** extraction aborts with HTTP 400 without modifying existing `problem_case` rows or live testcase files

#### Scenario: Unpaired testcase archive is rejected
- **WHEN** a ZIP archive contains `1.in`, `1.out`, and `2.in` without `2.out`
- **THEN** the API rejects the upload with HTTP 400 `ErrorCode::ProblemTestcaseInvalid`

#### Scenario: ZIP import orders numbered testcases naturally instead of ASCII order
- **WHEN** an authorized user uploads a ZIP containing `1.in/1.out`, `2.in/2.out`, and `10.in/10.out` in either `replace` or `append` mode
- **THEN** `problem_case.sort_order` is assigned in natural numeric order (`1.in`, `2.in`, `10.in`) rather than ASCII order (`1.in`, `10.in`, `2.in`)

### Requirement: Batch testcase reorder updates sort_order atomically with strict permutation validation
`PUT /api/admin/problems/{id}/testcases/reorder` MUST accept `TestcaseReorderRequest { case_ids: Vec<i64> }`, lock `problem` `FOR UPDATE`, verify `case_ids` is a non-empty exact permutation of all existing `problem_case` rows, update `sort_order = 0..n-1`, bump `problem.judge_version`, write `operation_log`, populate disk file sizes BEFORE `tx.commit()` (rolling back on metadata failure), and return the ordered `Vec<TestcaseDto>`.

#### Scenario: Authorized batch reorder updates execution order and invalidates cached testcase metadata
- **WHEN** an authorized user submits an exact permutation of all testcase IDs for a problem to `PUT /api/admin/problems/{id}/testcases/reorder`
- **THEN** the API persists `sort_order = 0..n-1` atomically, bumps `problem.judge_version` once, writes an `operation_log` entry, and returns the updated list with snapshot file sizes ordered by `sort_order, id`
- **AND** subsequent submission testcase loading executes enabled testcases in the new `sort_order`

#### Scenario: Missing testcase file during reorder rolls back all database mutations
- **WHEN** a testcase file on disk is missing while `PUT /api/admin/problems/{id}/testcases/reorder` populates response file sizes inside the `FOR UPDATE` lock
- **THEN** the transaction rolls back before commit so `problem_case.sort_order`, `problem.judge_version`, cache epochs, and `operation_log` remain unchanged

#### Scenario: Invalid reorder permutation is rejected without mutating state
- **WHEN** a client submits an empty list, duplicate IDs, a subset missing an existing testcase, or a foreign testcase ID to `PUT /api/admin/problems/{id}/testcases/reorder`
- **THEN** the API rejects the request with HTTP 400 `ErrorCode::ProblemTestcaseInvalid` without modifying `sort_order`, `problem.judge_version`, or `operation_log`

### Requirement: Classic testcase manager supports drag and button reordering, natural upload order, and PrimeVue file replacement
The Classic testcase manager MUST omit OI columns (`分数`/`子任务`), provide readable light/dark selection contrast, use PrimeVue `FileUpload` for file replacement, sort multi-file uploads naturally, and guard drag/Up/Down/natural-sort `PUT /testcases/reorder` calls by problem ID and monotonic generation without auto-resending uncertain outcomes.

#### Scenario: Admin reorders testcases and replaces a single testcase file via PrimeVue FileUpload
- **WHEN** an admin drags a testcase row, clicks Up/Down, or clicks one-click natural sort, and opens the single-case file replacement dialog
- **THEN** the UI omits `分数` and `子任务` columns, renders PrimeVue `FileUpload` instead of raw `<input type="file">`, sends a single full `case_ids` permutation to `PUT /api/admin/problems/{id}/testcases/reorder`, and refreshes authoritative order on definite rejection

#### Scenario: Problem switches, slow reads, and uncertain reorder responses stay isolated
- **WHEN** an admin switches problems (`A -> B` or `A -> B -> A`) during an in-flight reorder, a slower earlier `GET /testcases` resolves after a reorder completes, or a reorder response drops after server commit
- **THEN** stale responses from previous problems, generations, or earlier reads never overwrite current rows, selection, or error state
- **AND** on an uncertain reorder failure the UI does not auto-resend or claim rollback, disables stale-order actions until authoritative refresh succeeds, and exposes retry if refresh fails
