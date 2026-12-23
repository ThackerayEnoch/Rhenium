# Tasks: Part 1 — Stabilize `go-judge` Rejudge Memory, Problem Validation & Visibility, SPJ Default, and Global TopCenter Toast

## Block 1A: `go-judge` Memory/Concurrency Hardening, Active Standards, `0011` Migration & `rhenium-problem` Validation (Items 1, 2, 16)

- [x] **1.1 Isolate `HttpGoJudgeClient` cleanup semaphore with end-to-end timeout, add cancel-safe `RemoteFileCache` singleflight, clean recovery residual outputs, and derive `CheckerCache` TTL from `GO_JUDGE_FILE_TIMEOUT` (Item 1)** *(Completed & FINAL_APPROVED in `67fe8ed` / `msg_d24b7f5f4c0e`)*
  - `backend/crates/rhenium-infra/src/config.rs`: add `file_timeout_secs: u64` to `GoJudgeConfig` (default `600`, env `GO_JUDGE_FILE_TIMEOUT` parsing Go duration suffixes `s`/`m`/`h` or bare seconds; reject `<= 60s` or invalid syntax at startup, minimum valid `61s`).
  - `backend/apps/rhenium-judger/src/spj.rs` & `main.rs` & `executor/mod.rs`: wire `file_timeout_secs` into `CheckerCache::new_with_ttl` deriving `ttl_secs = (file_timeout_secs * 4 / 5).min(file_timeout_secs - 60)` (`61s -> 1s`, `5m -> 240s`, `10m -> 480s`, guaranteed `>= 60s` shorter than `ES_FILE_TIMEOUT`).
  - `backend/apps/rhenium-judger/src/sandbox/mod.rs`: split `delete_file` onto `delete_permits: Arc<Semaphore>` (`max_concurrency.max(4)`) and wrap BOTH permit acquisition and HTTP `DELETE` in `tokio::time::timeout(Duration::from_secs(5).min(self.default_timeout), ...)` returning `SandboxErrorKind::Transient` on timeout.
  - `backend/apps/rhenium-judger/src/sandbox/files.rs`: add cancel-safe per-digest singleflight coalescing (`StdMutex<HashMap<[u8; 32], Arc<Notify>>>` + RAII drop guard, zero new crates, strict lock order `state` then `in_flight`) preserving `MAX_ENTRIES`, `MAX_BYTES`, `invalidate`, and deferred ref-counted deletion.
  - `backend/apps/rhenium-judger/src/sandbox/recovery.rs`: on unrecoverable `File Error` (`selected.is_empty()`), clean all `temporary_output_guards` and clear `result.file_ids` before returning.
  - Unit tests (`rhenium-infra` + `rhenium-judger`):
    1. `GO_JUDGE_FILE_TIMEOUT` parsing & boundary checks: `0s`/`30s`/`60s` rejected at startup; `61s -> 1s`, `5m (300s) -> 240s`, default `10m (600s) -> 480s`, `1h (3600s) -> 2880s`.
    2. All `max_concurrency` `/run` permits saturated → `delete_file` still completes immediately via `delete_permits`.
    3. All `delete_permits` exhausted → `delete_file` times out end-to-end (queuing + HTTP) within `<= 5s` returning `SandboxErrorKind::Transient`.
    4. 8+ concurrent `RemoteFileCache::get_or_upload` misses for the same digest → 1 `upload_file` call and shared guard; leader cancellation and leader error unblock followers cleanly without deadlock.
    5. Unrecoverable `File Error` (`selected.is_empty()`) with residual `copy_out_cached` `file_ids` → deletes residual outputs and clears `file_ids`.

- [x] **1.2 Configure disk-backed `ES_DIR`, environment-isolated Compose defaults, and align active security standards + ADR-0002 (Item 1)** *(Code/Compose/docs/render verification completed & FINAL_APPROVED in `67fe8ed` / `msg_d24b7f5f4c0e`; isolated Docker container filestore & 3,000-submission OOM stress gate and root `.env` render remain **NOT RUN / UNVERIFIED** pending a Docker-capable host)*
  - `deploy/docker/Dockerfile.go-judge`: `RUN mkdir -p /var/lib/go-judge && chmod 0700 /var/lib/go-judge`.
  - `deploy/compose.dev.yml` & `deploy/compose.infra.yml`: set `ES_DIR: ${GO_JUDGE_DIR:-/var/lib/go-judge}`, `ES_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}`, `ES_PARALLELISM: ${GO_JUDGE_PARALLELISM:-4}`, `GOMEMLIMIT: ${GO_JUDGE_GOMEMLIMIT:-1536MiB}`, `mem_limit: ${GO_JUDGE_MEM_LIMIT:-2g}`, `pids_limit: ${GO_JUDGE_PIDS_LIMIT:-1024}` on `go-judge` (zero testcase mounts), and `JUDGER_MAX_CONCURRENCY: ${JUDGER_MAX_CONCURRENCY:-4}` + `GO_JUDGE_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}` on `rhenium-judger` (`compose.dev.yml`).
  - `deploy/compose.prod.yml`: set `ES_DIR: ${GO_JUDGE_DIR:-/var/lib/go-judge}`, `ES_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}`, and prod-scoped `GO_JUDGE_PROD_PARALLELISM:-8`, `GO_JUDGE_PROD_MEM_LIMIT:-4g`, `GO_JUDGE_PROD_GOMEMLIMIT:-3GiB`, `GO_JUDGE_PROD_PIDS_LIMIT:-1024`, `JUDGER_PROD_MAX_CONCURRENCY:-8`, `GO_JUDGE_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}` so dev `.env` templates cannot silently downgrade prod `8`/`4g` to `4`/`2g`.
  - `.env.example`: clearly mark as local dev/infra template only; align `JUDGER_MAX_CONCURRENCY=4` and commented `GO_JUDGE_*` defaults (never modify user's `.env`).
  - `docs/standards/security-and-testing.md` & `docs/adr/0002-go-judge-privileged-defense-in-depth-and-toolchain-image.md`: update active runtime config references and append a dated ADR amendment without altering historical Step 8.5 text or `docs/audit/go-judge-isolation-review.md`.
  - Verification:
    - Render effective configs for all 3 modes (`compose.dev.yml`, `compose.infra.yml`, `compose.prod.yml`): assert dev `GO_JUDGE_MEM_LIMIT=2g GO_JUDGE_PARALLELISM=4 JUDGER_MAX_CONCURRENCY=4` leaves `compose.prod.yml` at `4g / 8 / 8`; assert explicit `GO_JUDGE_PROD_MEM_LIMIT=6g GO_JUDGE_PROD_PARALLELISM=6 JUDGER_PROD_MAX_CONCURRENCY=6` overrides prod cleanly; detect stale `JUDGER_MAX_CONCURRENCY=8` / `GO_JUDGE_FILE_TIMEOUT=1h` in existing `.env`.
    - **Isolated container & 3,000-submission OOM stress gate** (reproducible script/ignored test against isolated container + isolated PG/Redis/RabbitMQ vhost):
      1. Inspect `/var/lib/go-judge` (`stat` `0700`, `df -T` non-tmpfs/non-`/dev/shm`), verify `POST /file` writes inside `/var/lib/go-judge` and `DELETE /file/{id}` deletes it.
      2. Seed a known-passing C++ ACM fixture problem with 3 testcases (2 small `<= 64 KiB` + 1 shared `> 1 MiB` input ~`1.5 MiB`) and 3,000 passing C++ submissions, trigger a real batch rejudge (`judge_version + 1`) at `JUDGER_MAX_CONCURRENCY=4`, `mem_limit=2g`, `GOMEMLIMIT=1536MiB`, `ES_PARALLELISM=4`, `ES_DIR=/var/lib/go-judge`, `ES_FILE_TIMEOUT=10m`. Assert: **0 OOM kills, 0 container restarts, 3,000/3,000 submission IDs `Accepted (0)` at the new `judge_version` with 3/3 `submission_case` rows each (`9,000` total), and `/var/lib/go-judge` draining to `<= 32 MiB` within 60s**. Negative check: gate FAILS on ANY `CompileError`, `SystemError`, non-`Accepted`, stale `judge_version`, or `< 3` executed cases even with 0 OOMs.
      3. If Docker daemon is unavailable in the execution host, record this gate explicitly as **NOT RUN / UNVERIFIED** and do not claim Item 1 OOM resolution verified until run on a Docker-capable host.

- [x] **1.3 Add idempotent `0011_normalize_problem_visibility.sql`, fix legacy importer, and harden `rhenium-problem` validation & visibility (Items 2, 16)** *(Completed & FINAL_APPROVED in `67fe8ed` / `msg_d24b7f5f4c0e`, including isolated PG 3/3, `system-config-migration.sh` 5/5, `DB_init.sql` byte parity, and real isolated API HTTP test 1/1)*
  - `db/migrations/0011_normalize_problem_visibility.sql`: lock `problem`, normalize `visibility NOT IN (1, 2)` to `2`, bump `cache_epoch` (`problem_display` per changed ID + `problem_create` if any changed) only when rows change, and idempotently add `chk_problem_visibility CHECK (visibility IN (1, 2))`.
  - `db/DB_init.sql`: add `CHECK (visibility IN (1, 2))` on `problem.visibility`.
  - `backend/apps/rhenium-api/tests/live_e2e.rs`: register `db/migrations/0011_normalize_problem_visibility.sql` (+1/-0).
  - `db/legacy-migration/migrate_mysql_to_pg.py`: normalize legacy `auth` fail-closed as `1 if auth == 1 else 2` + add unittest in `db/legacy-migration/test_language_migration.py` covering `auth ∈ {0, 1, 2, 3, None}`.
  - `backend/crates/rhenium-problem/src/problem/{service.rs, catalog.rs}`:
    - Fail-closed `visibility != 1` checks in `cached_view`, `detail`, and active-contest unlock guard in `update`.
    - Filter `admin_detail` `language_ids` to `JOIN language l ON l.id = pl.language_id WHERE pl.problem_id = p.id AND l.is_enabled = TRUE ORDER BY pl.language_id`.
    - Replace catch-all `"invalid problem fields"` in `validate_problem` with specific safe field-level messages (HTTP 400 `ErrorCode::ValidationFailed`), keeping `SubmissionLanguageUnsupported` (HTTP 400) for disabled/missing languages and `ProblemAlreadyExists` (HTTP 409) for duplicate `display_id`.
  - Tests:
    - Isolated PG migration test verifying `0011` normalizes `0`/`3` → `2`, leaves `1`/`2` and their `updated_at` untouched, bumps `cache_epoch` only for changed rows, enforces `chk_problem_visibility`, and performs zero writes on repeat run.
    - `rhenium-problem` unit/integration tests covering field-specific `validate_problem` messages (including mixed CJK/ASCII, non-BMP 128 vs 129 title, single-side example 65,536 vs 65,537 UTF-8 bytes, NUL `\0`), disabled language ID returning `SubmissionLanguageUnsupported`, `visibility != 1` returning `403 ProblemHidden`, and `admin_detail` omitting disabled legacy languages so `PUT` succeeds.

## Block 1B: Single-Container TopCenter Toast, Safe 4xx Error Surfacing & Problem Editor / SPJ Default (Items 2, 3, 4, 16)

- [x] **1.4 Implement single-container PrimeVue TopCenter Toast, single-fire deduplication, and safe 4xx `ApiError.serverMessage` (Item 4)** *(Completed & FINAL_APPROVED in `4027a33` / `msg_ccf279544150`)*
  - `frontend/src/api/errors.ts`: capture trimmed non-empty `serverMessage` from `body.message` on `4xx` responses only (omit on `5xx`).
  - `frontend/src/shared/notify.ts`: create `useNotify()` wrapping PrimeVue `useToast()` with `success` / `info` / `warn` / `error` presets and short-window duplicate suppression.
  - `frontend/src/app/App.vue` & `frontend/src/themes/classic/layout/SessionAlerts.vue`:
    - Mount ONE `<Toast position="top-center" />` in `App.vue` (remove default top-right `<Toast />`, unused `group="bl"`, and the second `<Toast>` inside `SessionAlerts.vue`).
    - Render session recovery alerts (`session-restore` / `session-logout` with retry buttons) inside the shared `#message` slot in `App.vue`; update `SessionAlerts.vue` to track and remove only its own message instances via `toast.remove(msg)` (never `removeGroup`).
  - `frontend/src/features/admin/requests.ts`: update `useAdminError` to prefer safe `reason.serverMessage` on `VALIDATION_FAILED` and 4xx errors; establish single-fire ownership in `useAdminAction` / `useAdminQuery` so pages never double-toast the same failure.
  - Migrate all operation success/error/warn/info alerts and API error banners across Auth, Portal, Classic, and Admin views to `useNotify()` TopCenter Toast, removing layout-shifting `<p role="alert">`, `<p role="status">`, ad-hoc error `<div>`, and inline action-feedback `<Message>` elements while preserving `ErrorState.vue`, `LoadingState.vue`, DataTable `#empty`, page recovery/retry buttons (e.g., `StatusDetail.vue`, `AccessDenied.vue`, `ProblemSubmission.vue`), checker stderr `<pre>`, and interactive `SettingsConflict`/`SettingsRepair` panels.

- [x] **1.5 Fix Problem Editor validation parity and non-destructive SPJ default `C++ 11` (Items 2, 3, 16)** *(Completed & FINAL_APPROVED in `4027a33` / `msg_ccf279544150`)*
  - `frontend/src/features/admin/problemEditor.ts` & `frontend/src/themes/classic/pages/admin/problem/ProblemEdit.vue`:
    - Implement exact cross-layer validation parity (`codepointLen` for `title` `1..=128` & `spj_language <= 16`, `utf8Bytes` independently for `example.input`/`example.output`/`spj_code <= 65536`, `hasNul` on all text fields, `display_id` optional `^[A-Za-z0-9_-]{1,32}$`, `visibility ∈ {1, 2}`, `time_limit_ms ∈ 100..=30000`, `memory_limit_mb`/`stack_limit_mb ∈ 16..=2048`, `examples <= 20`, `tag_ids <= 20`, `language_ids 1..=50`).
    - Defensively intersect loaded `draft.language_ids` with enabled `languages.data` once loaded in edit mode.
    - Implement unified `ensureDefaultSpjLanguage()`: fills `'C++ 11'` (displayed as `C++`, fallback to first enabled `is_spj` language) ONLY when `spj_language` is blank/invalid; called after `load()` (AFTER capturing `initialChecker`), on `changeMode()`, and via reactive watcher on `[judge_mode, spj_language, spjLanguages]`. Switching `spj` ↔ `interactive` preserves valid non-default selections (e.g. `'C++ 20 With O2'`), and loading an existing saved `'C++ 17'` SPJ problem preserves it without falsely forcing recompilation.
    - Keep expanding collapsed advanced settings and focusing the invalid field on validation failure while emitting the actionable error via TopCenter Toast.
  - Vitest unit/component tests:
    - `ApiError` 4xx `serverMessage` preservation vs 5xx sanitization.
    - Single TopCenter `<Toast position="top-center" />` mounting: simultaneous session recovery warning + ordinary error stack with zero overlap on narrow/desktop layout, retry button clickable, clearing session warning does not dismiss ordinary toasts; single-fire deduplication between request layer and page layer.
    - `ProblemEdit.vue` / `problemEditor.ts`: both async load orderings, same-component problem switch to a blank-language checker problem, `spj` ↔ `interactive` preserving `'C++ 20 With O2'`, blank defaulting to `'C++ 11'` (rendered as `'C++'`), saved `'C++ 17'` not forcing recompile, canonical name on compile/save, and cross-layer validation parity (mixed CJK, non-BMP 128/129, single-side 65,536/65,537 UTF-8 bytes, NUL, disabled ID).
    - Affected Classic & Admin component tests updated to assert TopCenter Toast feedback and preserved retry actions.

## Verification Plan & Known Baseline Debt

- **OpenSpec Gate**:
  - `make openspec-check` (`pnpm exec openspec validate --all --strict` + `pnpm exec openspec validate --archived`)
- **Block 1A Gates**:
  - `make fmt-check` & `git diff --check`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings`
  - `cargo test --manifest-path backend/Cargo.toml --workspace --locked`
  - Isolated PG test for `0011_normalize_problem_visibility.sql` (`cargo test --manifest-path backend/Cargo.toml -p rhenium-api --test ... -- --ignored --nocapture`)
  - `PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest discover -s db/legacy-migration -p 'test_*.py'`
  - `make verify-contracts`
  - Compose render check across `compose.dev.yml`, `compose.infra.yml`, `compose.prod.yml`
  - Isolated container filestore & 3,000-submission OOM stress gate (must run on Docker-capable host before claiming Item 1 OOM resolution verified)
- **Block 1B Gates**:
  - `git diff --check`
  - `cd frontend && pnpm run check`
  - `cd frontend && pnpm exec tsc --noEmit`
  - `cd frontend && pnpm run test <targeted test files>` and full `cd frontend && pnpm run test`
  - `cd frontend && pnpm run build`
- **Known Baseline Debt (report honestly, never misclassify as full green)**:
  - `frontend/src/app/App.test.ts:128,152`: 2 pre-existing Vitest failures (`159/161` baseline).
  - Playwright / Chrome E2E: 27 pre-existing baseline failures (not part of Block 1B gate).
  - Level 3 release/production rollout still requires explicit human approval and completion of the isolated container stress gate.
