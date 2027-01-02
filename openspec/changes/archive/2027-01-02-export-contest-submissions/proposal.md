# Proposal

## Why

Contest managers and instructors need to export contest submissions together with source code for grading, archiving, and plagiarism checks (e.g., MOSS/JPlag), supporting both accepted-only (`AC`) and all submissions. Existing `GET /api/submissions` returns cursor-paginated metadata without source code, so exporting submissions with code requires a dedicated, access-controlled, concurrency-bounded, audited backend ZIP export endpoint and matching Classic frontend actions.

## What Changes

- **Backend & OpenAPI Contract (`rhenium-contest`, `rhenium-api`, `contracts/openapi.json`)**:
  - Add `GET /api/admin/contests/{id}/submissions/export?scope=ac|all` under the existing contest admin read route gate (`ContestAdminRead`), enforcing live session/principal verification (`tx_check::actor`), per-contest `ContestPolicy::StaffManage` (`FullManage` or本场 `Collaborator`), and `submission:view:all` (or `sysadmin`) before validating `scope`.
  - Enforce a process-wide non-blocking concurrency budget (`MAX_CONCURRENT_SUBMISSION_EXPORTS = 2`, returning HTTP 429 `RATE_LIMIT_EXCEEDED` when saturated without loading source code or writing an audit row) and pre-fetch count/size bounds (`<= 10,000` submissions and `<= 32 MiB` raw source bytes, returning HTTP 400 `VALIDATION_FAILED`) inside a `REPEATABLE READ, READ ONLY` snapshot of in-window current-lineup submissions (matching `GET /api/admin/contests/{id}/statistics`, without excluding staff).
  - Package a deflated UTF-8 ZIP archive in `spawn_blocking` (writing `submissions.csv` row-by-row directly into `ZipWriter`, releasing the DB connection before compression, and holding the concurrency permit through blocking completion and response body transfer):
    - `submissions.csv` (UTF-8 BOM, CRLF RFC 4180 quoting, spreadsheet formula-injection neutralization on text cells) with 12 columns: `提交编号`、`题目ID`、`比赛内题目编号`、`题目名`、`提交作者ID`、`提交作者用户名`、`提交作者昵称`、`编程语言`、`判题情况`、`提交时间`、`代码文件`、`提交代码`;
    - Standalone bit-exact UTF-8 source files under validated relative POSIX paths `codes/<seq>_<problem_id>/<author_dir>/<submit_id>_<verdict>.<ext>`.
  - Commit an `operation_log` audit row (`op_type = "EXPORT"`, `target_type = "contest"`, `target_id = contest_id`) before returning `200 OK` (`application/zip`, `Cache-Control: private, no-store`, `X-Content-Type-Options: nosniff`), failing closed on audit error.
  - Update `backend/Cargo.lock` with the minimal `rhenium-contest -> zip` workspace dependency edge and synchronize generated contracts via `make sync-contracts` and `make verify-contracts` (zero database schema migrations).
- **Classic Frontend (`frontend/`)**:
  - Synchronize `frontend/src/api/generated/schema.d.ts` via `make sync-contracts`, add `exportContestSubmissions` API client helper and shared composable/download helper with in-flight lock, `AbortController` cleanup on contest switch/unmount, safe filename formatting, and 4xx `serverMessage` error surfacing (including HTTP 429 saturation) while keeping 5xx sanitized.
  - Add `导出所有 AC 提交` and `导出全部提交` buttons to BOTH:
    - Contest submission list (`StatusIndex.vue` via `homeworkDetail.vue`);
    - Admin contest statistics page (`ContestStatistics.vue`);
    with unified visibility matching backend authorization: `ContestAdminRead` (`canOpenAdminPage(user, 'ContestStats')` / `contest:update:*`) ∧ per-contest `can_manage` ∧ `submission:view:all` (with `sysadmin` honored).
- **Out of Scope**:
  - Relaxing the existing `ContestAdminRead` route gate for collaborators who lack admin contest read permissions.
  - Modifying `GET /api/submissions` or `GET /api/submissions/{id}` contracts or visibility rules.
  - Asynchronous background export jobs / persistent export file storage.
  - Changing formal ACM scoreboard ranking or existing Excel rank exports (`RankingComponent.vue`).
  - Filtering exported submissions by `hide_admin_in_rank` or exporting submissions outside the scheduled contest window or removed from the contest lineup.

## Capabilities

### New Capabilities

### Modified Capabilities
- `contest-rank-and-clarifications`: Add authorized, concurrency-bounded, audited ZIP export of in-window contest submissions (`ac` or `all`) with summary CSV and per-problem/author standalone source files, plus Classic frontend export triggers on both the contest submissions tab and admin contest statistics page.

## Impact

- **Backend (`Codex` scope during implementation; strictly forbidden from editing `frontend/**`)**: `backend/crates/rhenium-contest/Cargo.toml`, `backend/Cargo.lock` (minimal `rhenium-contest -> zip` edge only), `backend/crates/rhenium-contest/src/rank/{mod.rs,dto.rs,export.rs}`, `backend/crates/rhenium-contest/tests/submission_export.rs`, `backend/apps/rhenium-api/src/openapi.rs`, `backend/apps/rhenium-api/src/openapi/tests.rs`, `backend/apps/rhenium-api/src/router_tests/contest.rs`, and `contracts/openapi.json` (exported via `gen_openapi`).
- **Contract Sync & Frontend (`Gemini` scope after backend review)**: Run `make sync-contracts` to synchronize `contracts/openapi.json`, `contracts/ts/` (verified zero unintended drift), and `frontend/src/api/generated/schema.d.ts`, verify via `make verify-contracts`, and implement `frontend/src/features/admin/contestApi.ts`, `frontend/src/features/contests/submissionExport.ts`, `frontend/src/themes/classic/pages/submissions/StatusIndex.vue`, `frontend/src/themes/classic/pages/contests/homeworkDetail.vue`, `frontend/src/themes/classic/pages/admin/contest/ContestStatistics.vue`, and targeted Vitest suites.
- **Database / Deployment**: No PostgreSQL migrations; deploy backend before frontend so `GET /api/admin/contests/{id}/submissions/export` is live when the new UI buttons appear.
