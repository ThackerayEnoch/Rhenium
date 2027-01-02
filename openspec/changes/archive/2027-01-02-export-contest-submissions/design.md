# Design

## Context

Rhenium already exposes admin contest analytics under `rhenium-contest::rank` (`GET /api/admin/contests/{id}/statistics` and `/statistics/students`) using a shared `eligible_submissions!` SQL definition (current existing contest lineup `contest_problem JOIN problem`, `submission.contest_id = $1`, and `created_at BETWEEN start_time AND end_time`, without excluding staff). Existing `GET /api/submissions` omits `submission.code`, while `rhenium-problem::testcase` already packages ZIP archives with workspace dependency `zip = "=9.0.5"`.

Owner decisions (`Item 86`, `e1687`):
1. Export format: ZIP archive containing a summary CSV (`submissions.csv`) plus standalone source files organized by contest problem and author.
2. UI placement: Both Classic contest submissions tab (`homeworkDetail.vue` -> `StatusIndex.vue`) and Classic admin contest statistics page (`ContestStatistics.vue`).
3. Submission scope: In-window submissions for the contest's current existing problem lineup, without excluding staff/admins (matching `ContestStatistics`).
4. Summary columns: Owner's 8 requested fields (`题目ID`, `比赛内题目编号`, `题目名`, `提交作者ID`, `提交作者昵称`, `提交时间`, `提交代码`, `判题情况`) plus 3 approved extras (`提交编号`, `提交作者用户名`, `编程语言`) and the ZIP relative `代码文件` path column for direct traceability.

## Goals / Non-Goals

**Goals:**
- Provide a single, strongly authorized, concurrency-bounded, audited backend endpoint `GET /api/admin/contests/{id}/submissions/export?scope=ac|all` returning a deterministic ZIP archive (`application/zip`).
- Keep per-process memory bounded by combining per-request count/byte limits, a non-blocking process-wide concurrency semaphore, row-by-row CSV writing directly into `ZipWriter`, and releasing PostgreSQL connections before compression.
- Guarantee zero Zip-Slip / path-collision hazards and zero CSV formula injection in `submissions.csv`, while keeping standalone source files under `codes/` bit-exact UTF-8 for IDEs and plagiarism checkers.
- Keep frontend button visibility 100% aligned with backend authorization across both Classic entry points and protect against double-clicks, contest switches, and unmounts.

**Non-Goals:**
- No database migrations or new tables.
- No relaxation of the existing `ContestAdminRead` route gate.
- No changes to `GET /api/submissions`, `GET /api/submissions/{id}`, formal ACM scoreboard calculation, or existing Excel rank exports (`RankingComponent.vue`).
- No asynchronous job queue or server-side export file persistence.

## Decisions

### 1. Endpoint, Unified Authorization Gate, and Parameter Ordering
- **Route**: `GET /api/admin/contests/{id}/submissions/export` mounted in `rhenium-contest::rank::admin_routes()` inside `gated_contest_admin_read`, with `operation_id = "export_contest_submissions"`.
- **Three-Part Authorization Requirement (Backend & Frontend Parity)**:
  A caller MUST satisfy ALL THREE conditions (with `sysadmin` satisfying permission checks per `PolicyGuard`):
  1. **Admin Contest Read Gate (`ContestAdminRead`)**: holds `contest:create`, `contest:update` prefix (`contest:update` / `contest:update:*`), or `contest:view:all` (enforced pre-DB by `gated_contest_admin_read` middleware -> `403 PERM_FORBIDDEN`, and re-checked live via `tx_check::actor`).
  2. **Per-Contest Management (`ContestPolicy::StaffManage`)**: either `FullManage` (`contest:update:all` OR (`actor.user_id == contest.creator_id` AND `contest:update`)) OR本场 `Collaborator` (`contest_collaborator` row). Note: a contest creator who lacks `contest:update`/`contest:update:all` (and is not a collaborator) does NOT satisfy `FullManage`; a read-only `contest:view:all` `Viewer` is rejected with `403 PERM_RESOURCE_OWNERSHIP_REQUIRED`; missing contests return `404 CONTEST_NOT_FOUND`.
  3. **Global Submission Code Access (`submission:view:all`)**: checked via `PolicyGuard::require_permission(&live_actor, perm::SUBMISSION_VIEW_ALL)` -> `403 PERM_FORBIDDEN` when missing.
- **Query Validation After Authorization**:
  - Extract `query: Result<Query<ContestSubmissionExportQuery>, QueryRejection>` in the handler so invalid/missing `scope` or extra unknown fields (`#[serde(deny_unknown_fields)]`) are validated ONLY AFTER live authorization succeeds, returning `400 ErrorCode::BadRequest` (`"导出范围参数无效，仅支持 ac 或 all"`). Unauthorized callers always receive 401/403 even on malformed `scope`, with zero DB source reads and zero audit entries.

### 2. Process-Wide Concurrency Budget, Buffer Lifecycle, and Two-Phase DB Access
- **Why Process-Wide Concurrency Control Is Required**:
  - Even with a single-request cap of `MAX_EXPORT_SUBMISSIONS = 10_000` and `MAX_EXPORT_CODE_BYTES = 32 MiB`, a single export holds raw code rows in memory during packaging plus the resulting deflated ZIP buffer (containing both CSV and standalone files). Without a server-side concurrency limit, multiple tabs or concurrent admins could multiply memory usage simultaneously, and `tower_http` / HTTP request timeout (`http.rs:185`, default 30s) cannot immediately terminate an already-running `spawn_blocking` thread.
- **Bounded Concurrency Design**:
  - Define `MAX_CONCURRENT_SUBMISSION_EXPORTS: usize = 2` backed by a process-wide `OnceLock<Arc<Semaphore>>` (with an internal injectable `&Arc<Semaphore>` service entry point for deterministic concurrency/cancellation tests).
  - **Exact Execution Sequence (No DB Connection Held While Waiting or Compressing)**:
    1. **Phase 1 (`REPEATABLE READ, READ ONLY` transaction)**:
       - Run `let live_actor = tx_check::actor(&mut tx, &actor).await?;`.
       - **Explicitly re-verify `ContestAdminRead` on `live_actor`**: check via `PolicyGuard` (honoring `sysadmin`) that at least one of `perm::CONTEST_CREATE`, `perm::CONTEST_UPDATE` prefix (`has_permission_prefix(&live_actor, perm::CONTEST_UPDATE)`), or `perm::CONTEST_VIEW_ALL` holds; if none holds, immediately fail with `403 ErrorCode::PermForbidden` (`"无权执行此操作"`).
       - Then run `contest_decision(&mut tx, &live_actor, id, ContestPolicy::StaffManage, now_ms).await?` -> `PolicyGuard::require_permission(&live_actor, perm::SUBMISSION_VIEW_ALL)?` -> validate `scope`.
       - Run pre-flight bounds query on the exact same `lineup` + `eligible` CTE:
         `SELECT COUNT(*)::bigint, COALESCE(SUM(OCTET_LENGTH(s.code)), 0)::bigint`
         Reject `total_count > 10_000` or `total_code_bytes > 33_554_432` with `400 ErrorCode::ValidationFailed` BEFORE acquiring a permit or reading `s.code`.
       - Acquire an `OwnedSemaphorePermit` **non-blockingly** via `Arc::clone(semaphore).try_acquire_owned()`. If saturated, drop/rollback the read-only transaction immediately and return **HTTP 429 `ErrorCode::RateLimitExceeded`** (`"当前导出任务较多，请稍后重试"`) — zero source rows loaded, zero ZIP built, zero `operation_log` row, zero queued DB connections!
       - With the permit held, fetch eligible rows (`LEFT JOIN user_account`, `LEFT JOIN language`, `ORDER BY l.display_seq ASC, s.created_at ASC, s.id ASC`, defense-in-depth `LIMIT 10_001`), verify loaded count `<= 10_000` and summed `row.code.len() <= 33_554_432`, decode every `JudgeStatus`, and **commit/drop the read-only DB transaction immediately** before compression.
    2. **Phase 2 (`tokio::task::spawn_blocking`)**:
       - Move BOTH `rows` and `permit` into the `spawn_blocking` closure so that even if the HTTP request is cancelled or hits the HTTP request timeout mid-compression, `permit` stays held until the blocking thread actually finishes and drops `rows` and the ZIP writer (never released early!).
       - Write `submissions.csv` **row-by-row directly into `ZipWriter`** (`writer.start_file("submissions.csv", options)` + streaming each formatted row into `writer` without materializing a second full CSV `String` in RAM), then write each standalone `codes/...` file directly into `writer`, finish the ZIP into `Vec<u8>`, explicitly drop `rows`, and return `(bytes, permit)` on success (dropping `permit` automatically on error).
    3. **Phase 3 (Short Audit Write Transaction + Guarded Response Body)**:
       - Open a short write transaction to commit `record_admin_operation` (`op_type = "EXPORT"`, `target_type = "contest"`, `target_id = Some(id.get())`, `summary = "导出比赛提交记录"`, `detail = json!({ "scope": scope.as_str(), "submission_count": count, "archive_bytes": bytes.len() })`). Fail closed if audit persistence fails (dropping `bytes` and `permit` without returning the archive).
       - Wrap `bytes` and `permit` in a lightweight chunked `Body::from_stream` (64 KiB chunks) that holds `permit` until the response stream finishes or is dropped by the server/client, releasing both the buffer and permit cleanly upon completion or disconnect.

### 3. ZIP Layout, Path Sanitization, and CSV Security vs. Source Fidelity
- **`submissions.csv`**:
  - UTF-8 with BOM (`\u{FEFF}`), CRLF (`\r\n`), RFC 4180 quoting (`"` doubled as `""`).
  - Exact 12-column header order:
    `提交编号,题目ID,比赛内题目编号,题目名,提交作者ID,提交作者用户名,提交作者昵称,编程语言,判题情况,提交时间,代码文件,提交代码`
  - `提交时间`: RFC 3339 UTC formatted from `UtcDateTime`.
  - `判题情况`: short ASCII label (`AC`, `WA`, `TLE`, `MLE`, `RE`, `CE`, `PE`, `SE`, `Pending`, `Compiling`, `Judging`, `Cancelled`, `Failed`).
  - **CSV Formula Injection Neutralization**: Applied to all user/admin-controlled text cells (`题目名`, `提交作者用户名`, `提交作者昵称`, `编程语言`, `提交代码`): if raw text starts with `=`, `+`, `-`, `@`, `\t`, or `\r`, OR if `text.trim_start()` starts with `=`, `+`, `-`, or `@`, prefix `'` before RFC 4180 quoting.
- **Standalone Bit-Exact Source Files**:
  - Path: `codes/<problem_seq>_<problem_id>/<author_dir>/<submit_id>_<verdict>.<ext>` storing exact unmodified UTF-8 `row.code.as_bytes()`.
  - `<problem_seq>`: Excel-style sequence label matching frontend `sequenceLabel` (`0 -> A`, `25 -> Z`, `26 -> AA`; defensive `P{seq}` if negative).
  - `<author_dir>`: `u<user_id>_<safe_username>` when sanitized ASCII username is non-empty, else `u<user_id>`. Sanitization maps non-`[A-Za-z0-9._-]` to `_`, collapses consecutive `_`, trims leading/trailing `.`/`_`/`-`, truncates to 32 ASCII bytes, and rejects Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, case-insensitive) by falling back to `u<user_id>`.
  - `<ext>`: mapped case-insensitively from `language_name` (`c++`/`cpp`/`g++` -> `cpp`, `c`/`c ...`/`gcc` -> `c`, `python`/`pypy` -> `py`, `java` excluding `javascript` -> `java`, `rust` -> `rs`, `go`/`go ...`/`golang` -> `go`, `typescript` -> `ts`, `javascript`/`node` -> `js`, `pascal` -> `pas`, `kotlin` -> `kt`, `c#`/`csharp` -> `cs`, fallback `txt`).
  - Every ZIP entry path is checked via `rhenium_infra::storage::validate_archive_entry_path` and tracked in a `BTreeSet` (fail closed on collision).
- **Empty Export**: Zero matching rows returns HTTP 200 with a valid ZIP containing only header-only `submissions.csv` (UTF-8 BOM + header CRLF), zero `codes/` entries, and an `operation_log` row with `submission_count: 0`.
- **HTTP Headers & OpenAPI Responses**:
  - `200`: `Content-Type: application/zip`, `Content-Disposition: attachment; filename="contest_{id}_{scope}_submissions.zip"`, `Cache-Control: private, no-store`, `X-Content-Type-Options: nosniff`.
  - Document `200`, `400`, `401`, `403`, `404`, and `429` in `#[utoipa::path(...)]`.

### 4. Dependency Lockfile, Contract Sync Order, and Frontend Integration
- **Backend Dependency & Contract Workflow (`Codex` scope; zero `frontend/**` edits)**:
  - Add `zip.workspace = true` to `backend/crates/rhenium-contest/Cargo.toml` and update `backend/Cargo.lock` offline so ONLY the `rhenium-contest -> zip` edge is added (matching existing workspace-locked `zip 9.0.5`, zero new crate versions).
  - After updating `backend/Cargo.lock`, run all `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --locked`, and `gen_openapi --locked` checks.
  - Register `rank::export_submissions` and `rank::ContestSubmissionExportScope` in `backend/apps/rhenium-api/src/openapi.rs`; update OpenAPI counts (`103 -> 104` paths, `124 -> 125` operations) and route/security/429 assertions in `backend/apps/rhenium-api/src/openapi/tests.rs` and `backend/apps/rhenium-api/src/router_tests/contest.rs`; export `contracts/openapi.json` via `cargo run --locked --manifest-path backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out contracts/openapi.json`.
- **Full Contract Sync & Frontend (`Gemini` scope after backend review)**:
  - Run `make sync-contracts` (`./scripts/sync-contracts.sh`), inspect `git diff contracts/ frontend/src/api/generated/` to verify ONLY the new export endpoint/schema changed (and zero unintended drift in `contracts/ts/`), then run read-only `make verify-contracts`.
  - Add `exportContestSubmissions` in `frontend/src/features/admin/contestApi.ts` (`parseAs: 'blob'`, `cache: 'no-store'`, `signal`, `unwrap` on non-2xx so 4xx/429 JSON `serverMessage` surfaces cleanly).
  - Add shared `frontend/src/features/contests/submissionExport.ts`:
    - `canExportContestSubmissions(user, canManage)`: `Boolean(canManage) && Boolean(user) && (canOpenAdminPage(user, 'ContestStats') || user.perms.some((code) => code.startsWith('contest:update:'))) && hasAdminPermission(user, 'submission:view:all')` (reusing `frontend/src/features/admin/access.ts` and honoring `sysadmin`).
    - `buildSubmissionExportFilename(contestId, contestTitle, scope)` -> `比赛提交_${safeTitle || `竞赛${contestId}`}_${scope === 'ac' ? '仅AC' : '全部'}.zip`.
    - `useContestSubmissionExport(contestId, contestTitle)` with single in-flight lock, `AbortController` cleanup on contest switch/unmount, object-URL download + revoke, `isAuthHandled` suppression, and `apiErrorMessage` (4xx/429 `serverMessage`, 5xx sanitized).
  - Render `导出所有 AC 提交` and `导出全部提交` in both `homeworkDetail.vue` -> `StatusIndex.vue` (hidden on non-contest `/submissions` or when `!canExportContestSubmissions`) and `ContestStatistics.vue` (using `canExportContestSubmissions(auth.state.user, canViewStudents)`).

## Risks / Trade-offs

- **Deployment Ordering (Backend First)** → Roll out backend API before frontend bundle so `GET /api/admin/contests/{id}/submissions/export` exists before the new UI buttons ship.
- **HTTP Request Timeout vs. Blocking Compression** → Default `http.request_timeout_secs` (30s) is a runtime risk under heavy load, large near-limit archives, or slow clients, NOT a hard guarantee of completion; if a request times out mid-compression, the `spawn_blocking` task cannot be preempted immediately, so holding the concurrency permit inside the blocking task prevents retry storms from piling up memory until the task exits.
- **Per-Process Memory Budget vs. Multi-Instance Scaling** → `MAX_CONCURRENT_SUBMISSION_EXPORTS = 2` with `<= 32 MiB` raw code per request bounds per-API-process memory (~2× raw code + deflated archive peak, without a duplicate full CSV buffer), while leaving cross-instance global export throttling out of scope for synchronous single-request downloads.
- **CSV Formula Prefix vs. Standalone Source Files** → Formula neutralization in `submissions.csv` prevents spreadsheet execution; standalone files under `codes/` remain 100% bit-exact UTF-8 for compilers, IDEs, and plagiarism checkers.
- **Excel 32,767-Character Cell Limit** → `submissions.csv` itself does not truncate code, though Microsoft Excel truncates cells over 32,767 characters on open; standalone `codes/` files are unaffected.
