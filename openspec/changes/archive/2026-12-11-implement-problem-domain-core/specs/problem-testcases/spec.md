# Problem Testcases Specification

## Purpose

Define local-disk testcase management, large-file preview/download/export channels, small-text CRUD, safe ZIP batch extraction, single-case multipart replacement, and atomic `judge_version` invalidation without caching testcase bytes in Redis.

## ADDED Requirements

### Requirement: Testcase storage stays on local disk with ownership-guarded access and atomic judge_version bumps
All `/api/admin/problems/{id}/testcases*` endpoints MUST require `problem:testcase:manage` prefix middleware plus `PolicyGuard::require_owner_or_permission` against `problem:testcase:manage:all`. Testcase file bytes MUST be stored only under `<data_dir>/judge/testcase/problem_<id>/` and MUST never be cached in Redis. Every testcase mutation MUST lock the `problem` row `FOR UPDATE`, increment `problem.judge_version`, and record `operation_log`.

#### Scenario: Unauthorized collaborator requests problem testcases
- **WHEN** a `collaborator` without `problem:testcase:manage` requests `GET /api/admin/problems/{id}/testcases`
- **THEN** the route middleware rejects the request with HTTP 403 `ErrorCode::PermForbidden`

#### Scenario: Testcase mutation bumps problem.judge_version atomically
- **WHEN** an authorized user creates, updates, replaces, uploads, or deletes a testcase for a problem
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
ZIP uploads MUST reject encrypted entries, symlinks, path traversal, deeper nested directories, entry counts above 1000, unpaired `.in`/`.out` stems, empty archives, or cumulative actual decompressed bytes exceeding `storage.max_testcase_uncompressed_bytes` with HTTP 400 `ErrorCode::ProblemTestcaseInvalid` (or `FilePathInvalid`), while ignoring `__MACOSX/` and `.DS_Store` and safely unwrapping a single root folder.

#### Scenario: Zip Slip or Zip Bomb archive is rejected before mutating database state
- **WHEN** a ZIP archive contains a `../evil.in` entry or expands past `storage.max_testcase_uncompressed_bytes`
- **THEN** extraction aborts with HTTP 400 without modifying existing `problem_case` rows or live testcase files

#### Scenario: Unpaired testcase archive is rejected
- **WHEN** a ZIP archive contains `1.in`, `1.out`, and `2.in` without `2.out`
- **THEN** the API rejects the upload with HTTP 400 `ErrorCode::ProblemTestcaseInvalid`
