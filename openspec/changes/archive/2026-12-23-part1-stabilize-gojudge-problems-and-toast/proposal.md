# Proposal: Part 1 — Stabilize `go-judge` Rejudge Memory, Problem Validation & Visibility, SPJ Default, and Global TopCenter Toast

## Why

Production-like usage on Rhenium surfaced five foundational stability and usability defects (Item #54, Part 1 covering Owner Items 1, 2, 3, 4, 16):

1. **`go-judge` OOM during 3,000-submission rejudge (Item 1)**:
   - **Observed incident**: `rhenium-dev-go-judge-1` was killed by the Linux OOM killer while rejudging ~3,000 submissions.
   - **Observed code & manifest contributors (static inspection, awaiting isolated container stress verification)**:
     - `HttpGoJudgeClient::delete_file` shares the same `max_concurrency` semaphore as `/run`, `upload_file`, and `download_file`, allowing cleanup requests to queue behind saturated `/run` traffic.
     - `RemoteFileCache::get_or_upload` calls `POST /file` outside its lock without per-digest coalescing, allowing concurrent cold-cache misses to upload duplicate copies of large (`> 1 MiB`) testcases.
     - `sandbox::recovery::run_with_recovery_owned` returns unrecoverable `File Error` batches (`selected.is_empty()`) without cleaning residual `copy_out_cached` `file_ids`.
     - Docker Compose leaves `go-judge` without `ES_DIR` (using `/dev/shm` in-memory filestore), sets `ES_FILE_TIMEOUT=1h` (and `CheckerCache` TTL `3000s`), omits `GOMEMLIMIT`, and leaves dev `ES_PARALLELISM` unset (`NumCPU`) while `rhenium-judger` runs 8 concurrent tasks.
2. **Problem update fails with opaque `VALIDATION_FAILED: "invalid problem fields"` and admin list renders blank status (Items 2 & 16)**:
   - Legacy migration (`db/legacy-migration/migrate_mysql_to_pg.py`) copied MySQL `problem.auth` verbatim (including `0` or `3`) into `problem.visibility` (no `CHECK` constraint).
   - Admin list `<Select>` only defines `{1: 公开题目, 2: 隐藏题目}`, rendering `0` as blank; saving sends `visibility: 0` and fails `validate_problem`.
   - `GET /api/problems/{id}` only blocks `visibility == 2`, accidentally exposing `visibility = 0` rows by direct ID.
   - `validate_problem` collapses 13 distinct field checks into `"invalid problem fields"`, frontend `ApiError` discards `body.message`, `admin_detail` returns disabled legacy `language_ids` that `ProblemEdit.vue` cannot uncheck (failing `validate_references` with `SUBMISSION_LANGUAGE_UNSUPPORTED`), and `ProblemEdit.vue` lacks matching field validation.
3. **SPJ / Interactive default language is blank (Item 3)**: Although `0010` enabled `C++ 11` as the primary SPJ language (displayed as `C++`), `problemEditor.ts` initializes `spj_language: ''` and `changeMode()` clears it to `''` when switching modes.
4. **Fragmented layout-shifting notifications (Item 4)**: Classic and Admin views mix top-right `Toast`, inline `<Message>`, and raw `<p role="alert">` / `<p role="status">` / `<div>` banners that shift layout and hide backend validation reasons.

## What Changes

- **Block 1A (Backend, Judger, Migration, Deployment Config & Active Standards — Items 1, 2, 16)**:
  - Isolate `HttpGoJudgeClient::delete_file` on a dedicated cleanup semaphore with an end-to-end bounded timeout (`<= 5s` covering permit wait + HTTP I/O); add cancel-safe per-digest singleflight coalescing to `RemoteFileCache::get_or_upload`; clean residual `copy_out_cached` outputs on unrecoverable `File Error` in `sandbox::recovery`.
  - Parse `GO_JUDGE_FILE_TIMEOUT` in `GoJudgeConfig` (default `10m`, minimum `61s`, rejecting `<= 60s` or invalid syntax at startup) and derive `CheckerCache` TTL dynamically as `min(timeout * 4 / 5, timeout - 60s)` (strictly shorter than `ES_FILE_TIMEOUT` by `>= 60s` for every valid override such as `61s -> 1s`, `5m -> 240s`, `10m -> 480s`).
  - Update `Dockerfile.go-judge` (`/var/lib/go-judge`, mode `0700`), `deploy/compose.{dev,infra,prod}.yml`, `.env.example` (dev template only), `docs/standards/security-and-testing.md`, and an amendment section in `docs/adr/0002-go-judge-privileged-defense-in-depth-and-toolchain-image.md` (preserving historical Step 8.5 records and `docs/audit/go-judge-isolation-review.md`). Define explicit isolated container + 3,000-submission stress verification thresholds before marking Item 1 OOM fix as verified.
  - Add idempotent migration `db/migrations/0011_normalize_problem_visibility.sql` (plus `DB_init.sql` and `live_e2e.rs` registration) normalizing `problem.visibility NOT IN (1, 2)` to `2` (hidden, per Owner Q1), bumping `cache_epoch` only when rows change, and adding `CHECK (visibility IN (1, 2))`; fix `migrate_mysql_to_pg.py` to normalize legacy `auth` fail-closed (`1 if auth == 1 else 2`).
  - Harden `rhenium-problem`: enforce `visibility != 1` on public detail and active-contest unlock checks; filter `admin_detail.language_ids` to `is_enabled = TRUE`; return safe field-specific `ValidationFailed` (HTTP 400) messages from `validate_problem` while keeping existing reference error codes (`SubmissionLanguageUnsupported`, `ProblemAlreadyExists`) intact.
- **Block 1B (Frontend Unified TopCenter Toast + Problem Edit & SPJ Default — Items 2, 3, 4, 16)**:
  - Mount a **single** PrimeVue `<Toast position="top-center" />` in `App.vue` shared by both ordinary `useNotify()` (`success`/`info`/`warn`/`error`) messages and persistent session recovery alerts (removing any second overlapping TopCenter stack; session alerts remove only their own message references). Preserve safe 4xx `serverMessage` in `ApiError` (sanitizing 5xx). Remove layout-shifting inline text alerts while keeping structural UI and explicit retry/recovery actions.
  - Align client-side `ProblemEdit` validation with backend byte/codepoint/NUL rules, defensively filter disabled `language_ids`, and fill default SPJ language `'C++ 11'` (displayed as `C++`) ONLY when `spj_language` is blank/invalid—preserving saved non-default languages across hydration, reloads, and `spj` ↔ `interactive` switches.

## Capabilities

### New Capabilities
- `classic-global-notifications`: Single-container TopCenter PrimeVue Toast notification contract, non-overlapping session recovery alerts, single-fire deduplication, safe 4xx backend message surfacing, and removal of layout-shifting inline text alerts.

### Modified Capabilities
- `judger-execution`: Isolated cleanup concurrency with end-to-end timeout, singleflight remote file upload coalescing, unrecoverable `File Error` cached-output cleanup, `GO_JUDGE_FILE_TIMEOUT`-derived `CheckerCache` TTL, and disk-backed `go-judge` deployment guardrails with isolated stress-verification gates.
- `database-migrations`: Migration `0011_normalize_problem_visibility.sql` normalizing legacy non-`1|2` problem visibilities to `2` and adding `CHECK (visibility IN (1, 2))`.
- `problem-catalog`: Strict `visibility != 1` enforcement, enabled-only `admin_detail.language_ids`, field-specific `ValidationFailed` diagnostics preserving existing domain error codes, cross-layer validation parity, and non-destructive SPJ/interactive default language (`C++ 11`).

## Impact & Non-Goals

- **In Scope**: Owner Items 1, 2, 3, 4, 16 (Item #54 Part 1, Owner decisions Q1, Q2, Q6c; Level 3 change requiring explicit human approval of planning artifacts before implementation and explicit release/stress sign-off before production rollout).
- **Out of Scope**:
  - Owner Items 5–12 (Part 2), Items 13–15/17–18/25 (Part 3), Items 19–24 (Part 4).
  - Modifying user's local `.env`, changing public HTTP routes or existing `ErrorCode` variants, or altering historical audit records (`docs/audit/go-judge-isolation-review.md`).
  - Treating static manifest checks or unit tests as proof of production OOM immunity; real isolated container + 3,000-submission verification is an explicit separate acceptance gate.
