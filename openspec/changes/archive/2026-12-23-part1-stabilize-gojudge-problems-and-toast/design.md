# Design: Part 1 — Stabilize `go-judge` Rejudge Memory, Problem Validation & Visibility, SPJ Default, and Global TopCenter Toast

## 1. `go-judge` Memory & Concurrency Hardening (Item 1)

### 1.1 Dedicated Cleanup Concurrency & End-to-End Bounded Timeout (`HttpGoJudgeClient`)
- **Observed code issue**: `backend/apps/rhenium-judger/src/sandbox/mod.rs` acquires from `self.permits` (`max_concurrency`) for `/run`, `upload_file`, `download_file`, and `delete_file`. Under saturated `/run` traffic, `delete_file` queues behind `/run` and uses `default_timeout` (`180s`).
- **Design**:
  - Split `HttpGoJudgeClient` semaphores into:
    - `permits: Arc<Semaphore>` (`max_concurrency`) for `/run`, `upload_file`, and `download_file`.
    - `delete_permits: Arc<Semaphore>` (`max_concurrency.max(4)`) exclusively for `delete_file`.
  - Compute `let delete_timeout = Duration::from_secs(5).min(self.default_timeout);` and wrap the **entire** `delete_file` operation (`acquire_owned` on `delete_permits` + HTTP `DELETE /file/{id}` request/response) inside `tokio::time::timeout(delete_timeout, ...)` so queuing when `delete_permits` is exhausted AND network I/O are jointly bounded within `<= 5s` (returning `SandboxErrorKind::Transient` on timeout).

### 1.2 Cancel-Safe Singleflight Coalescing (`RemoteFileCache`)
- **Observed code issue**: `backend/apps/rhenium-judger/src/sandbox/files.rs` releases `self.state.lock()` before `upload_file(bytes)`, letting concurrent cold-cache misses upload duplicate copies of large (`> 1 MiB`) testcases.
- **Design**:
  - Keep `VecDeque`-based `CacheState` (`MAX_ENTRIES = 256`, `MAX_BYTES = 256 MiB`, `invalidate`, deferred ref-counted deletion) and add `in_flight: StdMutex<HashMap<[u8; 32], Arc<Notify>>>`.
  - Strict lock ordering: acquire `state` (`tokio::sync::Mutex`) first, then briefly lock `in_flight` (`StdMutex`) with zero `.await` inside `StdMutex` (never acquire `state` while holding `in_flight`).
  - Atomic flow in `get_or_upload(bytes)`:
    1. Compute `digest = Sha256::digest(bytes)`.
    2. Lock `state`: if `entries` hits `digest`, LRU-touch and return `Ok(Arc::clone(&entry.guard))`.
    3. While still holding `state`, lock `in_flight`:
       - If `digest` is already in `in_flight`, clone `Arc<Notify>`, call `let notified = notify.notified_owned();` before releasing `in_flight`, drop `in_flight` and `state`, `notified.await`, and loop.
       - Otherwise insert a fresh `Arc<Notify>`, build an RAII `InFlightGuard` (storing `&self.in_flight`, `digest`, `Arc<Notify>`), drop `in_flight` and `state`.
    4. Leader executes `self.client.upload_file(bytes).await`:
       - On success: re-lock `state`, insert/deduplicate entry, evict LRU over `MAX_ENTRIES`/`MAX_BYTES`, drop `InFlightGuard` (removing `digest` and calling `notify.notify_waiters()`), drop `state`, and clean evicted unreferenced guards.
       - On error or **future cancellation (drop)**: `InFlightGuard::drop` synchronously removes `digest` from `in_flight` and calls `notify.notify_waiters()` so waiting followers unblock without deadlock.

### 1.3 Recovery Residual Output Cleanup & Dynamic `CheckerCache` TTL
- **`sandbox/recovery.rs`**:
  - When `first` is `Ok(mut results)` with `is_file_error(&results)` and `selected.is_empty()` (unrecoverable `File Error`), extract `temporary_output_guards(client, request, &results)`, run `cleanup_best_effort().await` on each guard, and clear `result.file_ids.clear()` on every returned `RunResult` so no `copy_out_cached` file leaks and callers do not issue duplicate deletes.
- **`GoJudgeConfig` & `CheckerCache` TTL derivation (`rhenium-infra/src/config.rs`, `rhenium-judger/src/{main.rs, spj.rs}`)**:
  - Add `file_timeout_secs: u64` to `GoJudgeConfig` (default `600`, loaded from `GO_JUDGE_FILE_TIMEOUT` supporting Go duration suffixes `s`/`m`/`h`, e.g. `10m`, `5m`, `1h`, `600s`, or bare integer seconds; rejected fail-fast at startup if `<= 60s` or unparseable, so the minimum valid integer value is `61s`).
  - Pass `GO_JUDGE_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}` to **both** `go-judge` (`ES_FILE_TIMEOUT`) and `rhenium-judger` (`GO_JUDGE_FILE_TIMEOUT`) in Compose manifests so both services observe the exact same effective timeout.
  - Derive `CheckerCache` TTL deterministically via `checker_cache_ttl(file_timeout_secs)`:
    - `ttl_secs = (file_timeout_secs * 4 / 5).min(file_timeout_secs - 60)` (valid for all `file_timeout_secs >= 61`, guaranteeing `ttl_secs >= 1` AND `file_timeout_secs - ttl_secs >= 60`).
    - Examples: `60s` → rejected; `61s` → `1s` (`60s` headroom); `5m (300s)` → `240s` (`60s` headroom); `10m (600s)` → `480s` (`120s` headroom); `1h (3600s)` → `2880s`.

### 1.4 Deployment Guardrails, Active Standards Alignment & Isolated Stress Gates
- **Image & Compose manifests**:
  - `deploy/docker/Dockerfile.go-judge`: `RUN mkdir -p /var/lib/go-judge && chmod 0700 /var/lib/go-judge` (zero host testcase mounts).
  - `deploy/compose.dev.yml` & `deploy/compose.infra.yml`:
    - `go-judge`: `mem_limit: ${GO_JUDGE_MEM_LIMIT:-2g}`, `pids_limit: ${GO_JUDGE_PIDS_LIMIT:-1024}`, `shm_size: ${GO_JUDGE_SHM_SIZE:-512m}`, `ES_DIR: ${GO_JUDGE_DIR:-/var/lib/go-judge}`, `ES_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}`, `ES_PARALLELISM: ${GO_JUDGE_PARALLELISM:-4}`, `GOMEMLIMIT: ${GO_JUDGE_GOMEMLIMIT:-1536MiB}`.
    - `rhenium-judger` (`compose.dev.yml`): `JUDGER_MAX_CONCURRENCY: ${JUDGER_MAX_CONCURRENCY:-4}`, `GO_JUDGE_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}`.
  - `deploy/compose.prod.yml` (strictly isolated prod-only env variables with NO fallback to dev `GO_JUDGE_MEM_LIMIT` / `GO_JUDGE_PARALLELISM` / `JUDGER_MAX_CONCURRENCY` so dev `.env` overrides can never downgrade prod `8`/`4g`/`3GiB`):
    - `go-judge`: `mem_limit: ${GO_JUDGE_PROD_MEM_LIMIT:-4g}`, `pids_limit: ${GO_JUDGE_PROD_PIDS_LIMIT:-1024}`, `shm_size: ${GO_JUDGE_SHM_SIZE:-512m}`, `ES_DIR: ${GO_JUDGE_DIR:-/var/lib/go-judge}`, `ES_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}`, `ES_PARALLELISM: ${GO_JUDGE_PROD_PARALLELISM:-8}`, `GOMEMLIMIT: ${GO_JUDGE_PROD_GOMEMLIMIT:-3GiB}`.
    - `rhenium-judger`: `JUDGER_MAX_CONCURRENCY: ${JUDGER_PROD_MAX_CONCURRENCY:-8}`, `GO_JUDGE_FILE_TIMEOUT: ${GO_JUDGE_FILE_TIMEOUT:-10m}`.
    - **Existing production cutover check**: operators migrating an existing prod `.env` that previously set unprefixed `GO_JUDGE_MEM_LIMIT` / `GO_JUDGE_PARALLELISM` / `GO_JUDGE_PIDS_LIMIT` / `JUDGER_MAX_CONCURRENCY` MUST explicitly migrate those keys to `GO_JUDGE_PROD_*` / `JUDGER_PROD_MAX_CONCURRENCY` and verify `docker compose -f deploy/compose.prod.yml config` before cutover.
  - `.env.example`: clearly header-marked as **local dev/infra template only (do not copy directly to production)**; defaults aligned to `compose.dev.yml` (`JUDGER_MAX_CONCURRENCY=4`, commented `GO_JUDGE_DIR=/var/lib/go-judge`, `GO_JUDGE_FILE_TIMEOUT=10m`, `GO_JUDGE_PARALLELISM=4`, `GO_JUDGE_GOMEMLIMIT=1536MiB`, `GO_JUDGE_MEM_LIMIT=2g`, `GO_JUDGE_PIDS_LIMIT=1024`). Never modify user's local `.env`.
- **Active Standards & ADR Alignment**:
  - Update `docs/standards/security-and-testing.md:11` to reference `ES_DIR=/var/lib/go-judge`, `ES_FILE_TIMEOUT` (`10m` default, minimum `61s`), `ES_PARALLELISM`, and `GOMEMLIMIT`.
  - Append an **Amendment (2026-12-22)** section to `docs/adr/0002-go-judge-privileged-defense-in-depth-and-toolchain-image.md` recording the shift from `1h` in-memory filestore to disk-backed `ES_DIR` + `10m` default `ES_FILE_TIMEOUT` + dynamic `CheckerCache` TTL, without altering the historical Step 8.5 section or `docs/audit/go-judge-isolation-review.md`.
- **Operational Verification & Rollback Matrix (3 Environments)**:
  1. **Existing local `.env` + `compose.dev.yml`**: run `docker compose --env-file .env -f deploy/compose.dev.yml config` to detect stale `.env` overrides (e.g., old `JUDGER_MAX_CONCURRENCY=8` or `GO_JUDGE_FILE_TIMEOUT=1h`) before recreating containers; do not auto-edit `.env`.
  2. **`compose.infra.yml` + native host `rhenium-judger`**: ensure host `rhenium-judger` exports the same `GO_JUDGE_FILE_TIMEOUT` (default `10m`, minimum `61s`) and `JUDGER_MAX_CONCURRENCY` (`<= GO_JUDGE_PARALLELISM`) as the `go-judge` container.
  3. **`compose.prod.yml`**: render with `docker compose -f deploy/compose.prod.yml config` using a dedicated prod env file (never dev `.env`), verify `internal_judge_net`, zero host ports, zero testcase mounts, migrate any legacy unprefixed prod limits to `GO_JUDGE_PROD_*` / `JUDGER_PROD_MAX_CONCURRENCY`, and require explicit Level 3 human release approval.
  - **Rollback**: all `GO_JUDGE_*` / `JUDGER_*` knobs are env-overridable without rebuilding images; reverting env overrides and recreating containers restores prior limits.
- **High-Memory Problem Budget & Stress Verification Gate**:
  - **Budget inequality**: deployments MUST satisfy `container_mem_limit > active_concurrency × peak_single_task_memory + go_judge_runtime_headroom`. Even at `concurrency = 1`, a `2g` container **cannot** accommodate a problem whose execution actually allocates `2048 MiB` plus Go/sandbox overhead (or Java `2×` memory compensation); operators running high-memory problems MUST raise `mem_limit` and `GOMEMLIMIT` above `concurrency × peak_single_task_memory + headroom` in addition to tuning concurrency.
  - **Mandatory isolated verification gate (required before claiming Item 1 OOM fix is verified)**:
    1. **Filestore path proof**: inside an isolated container built from `Dockerfile.go-judge` with `ES_DIR=/var/lib/go-judge`, verify `/var/lib/go-judge` permissions (`0700`), filesystem type (disk overlay, not `/dev/shm` tmpfs), `POST /file` creates a file inside `/var/lib/go-judge`, and `DELETE /file/{id}` removes it.
    2. **3,000-submission reproducible stress drill**: seed an isolated fixture problem with **3 enabled testcases** (2 small inputs `<= 64 KiB` + **1 shared `> 1 MiB` input** ~`1.5 MiB` exercising `RemoteFileCache` singleflight + `ES_DIR` disk filestore) and **3,000 known-passing C++ ACM submissions** (e.g., summing/checksumming the input sequence so every testcase produces deterministic `Accepted`), then trigger a real batch rejudge advancing `judge_version` by `+1` across all 3,000 IDs through isolated PG/Redis/RabbitMQ vhost + `rhenium-judger` (`JUDGER_MAX_CONCURRENCY=4`) + `go-judge` (`mem_limit=2g`, `GOMEMLIMIT=1536MiB`, `ES_PARALLELISM=4`, `ES_DIR=/var/lib/go-judge`, `ES_FILE_TIMEOUT=10m`).
       - **Pass thresholds**:
         - **0 OOM kills** and **0 container restarts** on `go-judge`,
         - **Per-ID & new-`judge_version` reconciliation**: all **3,000/3,000** submission IDs reach `status = Accepted (0)` at the **new `judge_version`** (stale pre-rejudge rows do not count), AND every submission executes all **3/3 testcases** (`9,000` `submission_case` records at the new `judge_version`),
         - **`/var/lib/go-judge` post-drain**: shrinks to `<= 32 MiB` within 60s of completion.
       - **Negative gate criterion**: if ANY of the 3,000 submissions ends in `CompileError` / `SystemError` / non-`Accepted`, remains at an old `judge_version`, or executes `< 3` testcases, the stress gate **FAILS** even when OOM count = 0 and restart count = 0.
    3. If a host lacks Docker access during implementation, the run report MUST explicitly mark the OOM stress gate as **NOT RUN / UNVERIFIED** and may not mark Item 1 OOM resolution as verified until a Docker-capable host completes it.

---

## 2. Problem Visibility Normalization, Validation & Enabled-Language Hygiene (Items 2 & 16)

### 2.1 Migration `0011_normalize_problem_visibility.sql` & Legacy Importer
- **Migration**: `db/migrations/0011_normalize_problem_visibility.sql` (single transaction, strictly idempotent, registered in `backend/apps/rhenium-api/tests/live_e2e.rs`, `CHECK` mirrored in `db/DB_init.sql`):
  1. `LOCK TABLE problem IN SHARE ROW EXCLUSIVE MODE;`
  2. Normalize `visibility NOT IN (1, 2)` to `2` (hidden, per Owner Q1) and bump `cache_epoch` (`problem_display` per updated ID + `problem_create` `entity_id = 0`) ONLY when `normalized` is non-empty (`updated_at` and `cache_epoch` untouched on repeat run).
  3. Idempotently add `CONSTRAINT chk_problem_visibility CHECK (visibility IN (1, 2))` on `public.problem` only when absent in `pg_constraint`.
- **Legacy importer** (`db/legacy-migration/migrate_mysql_to_pg.py`):
  - Normalize legacy `auth` fail-closed: `1 if auth == 1 else 2`.

### 2.2 Backend `rhenium-problem` Hardening & Error-Code Boundary
- **Fail-closed visibility**:
  - `service.rs` (`cached_view`): `if visibility != 1 && !can_see_all` → `403 ProblemHidden`.
  - `catalog.rs` (`detail`): `if detail.row.visibility != 1 && !can_see_all` → `403 ProblemHidden`.
  - `service.rs` (`update`): `if old_visibility != 1 && request.visibility == 1` → active-contest lock check.
- **Enabled-only `admin_detail.language_ids`** (`catalog.rs`):
  - Query `SELECT pl.language_id FROM problem_language pl JOIN language l ON l.id = pl.language_id WHERE pl.problem_id = p.id AND l.is_enabled = TRUE ORDER BY pl.language_id`.
- **Explicit separation of field-format errors vs reference/domain errors**:
  - **Field-format/range checks (`validate_problem`, `ErrorCode::ValidationFailed`, HTTP 400)** return safe field-specific Chinese messages:
    - `title`: trimmed Unicode scalar count (`chars().count()`) not in `1..=128` or contains `\0` → `"题目标题不能为空，不能包含非法字符，且不超过 128 个字符"`
    - `display_id`: trimmed non-empty with `len() > 32`, non-ASCII, or byte outside `[A-Za-z0-9_-]` → `"展示编号仅支持字母、数字、下划线和连字符，且不超过 32 个字符"`
    - `visibility`: not `1 | 2` → `"题目可见性必须为公开(1)或隐藏(2)"`
    - `judge_mode`: not `default | spj | interactive` → `"判题模式无效"`
    - `time_limit_ms`: not in `100..=30_000` → `"时间限制需在 100 至 30000 ms 之间"`
    - `memory_limit_mb`: not in `16..=2_048` → `"内存限制需在 16 至 2048 MiB 之间"`
    - `stack_limit_mb`: not in `16..=2_048` → `"栈限制需在 16 至 2048 MiB 之间"`
    - `examples`: `len() > 20` or any single `input.len() > 65_536` (UTF-8 bytes) or `output.len() > 65_536` (UTF-8 bytes) or `\0` → `"样例数量不能超过 20 组，且单组输入输出各自不超过 64 KiB"`
    - `language_ids`: empty or `len() > 50` → `"请至少选择 1 种且不超过 50 种编程语言"`
    - `tag_ids`: `len() > 20` → `"标签数量不能超过 20 个"`
    - `description` / `input_desc` / `output_desc` / `hint`: contains `\0` → `"题面内容不能包含非法字符"`
    - `spj_code`: `len() > 65_536` (UTF-8 bytes) or contains `\0` → `"判题程序代码不能超过 64 KiB 且不能包含非法字符"`
    - `spj_language`: `chars().count() > 16` or contains `\0` → `"判题程序语言长度不能超过 16 个字符"`
    - Missing SPJ fields when `judge_mode != "default"` → `"请填写判题程序代码并选择编译语言"` (`ErrorCode::ValidationFailed`)
  - **Reference/domain errors (existing error codes strictly preserved)**:
    - Disabled or non-existent `language_ids` in `validate_references` → HTTP 400 `ErrorCode::SubmissionLanguageUnsupported` (`"题目包含未启用的编程语言"`).
    - Missing `tag_ids` → HTTP 400 `ErrorCode::ValidationFailed` (`"包含不存在的标签"`).
    - Non-SPJ or disabled `spj_language` → HTTP 400 `ErrorCode::ValidationFailed` (`"所选判题程序语言未启用或不支持特判"`).
    - Duplicate `display_id` → HTTP 409 `ErrorCode::ProblemAlreadyExists` (`"题目编号已存在"`).

---

## 3. Non-Destructive SPJ Default Language & Exact Cross-Layer Validation Parity (Items 2, 3, 16 Frontend)

### 3.1 Unified `ensureDefaultSpjLanguage()` Helper (`problemEditor.ts`)
- `defaultSpjLanguage(list)`: returns `'C++ 11'` if present in enabled `spjLanguages.value`, else `spjLanguages.value[0]?.name ?? ''`.
- `ensureDefaultSpjLanguage()`:
  - Guard: runs ONLY when `hasChecker.value && spjLanguages.value.length > 0`.
  - If `draft.value.spj_language?.trim()` is ALREADY non-empty AND present in `spjLanguages.value` (e.g., `'C++ 20 With O2'` or `'C++ 17'`), **do nothing**!
  - Only when `draft.value.spj_language` is blank/missing (or not an enabled SPJ language) does it assign `draft.value.spj_language = defaultSpjLanguage(spjLanguages.value)`.
- **Mode transition & snapshot rules**:
  - `changeMode(mode)`:
    - Switching to `'default'`: sets `judge_mode = 'default'`, clears `spj_code = ''`, `spj_language = ''`.
    - Switching `default → spj/interactive`: sets `judge_mode = mode`, clears `spj_code = ''`, calls `ensureDefaultSpjLanguage()` (fills `'C++ 11'`).
    - Switching **`spj ↔ interactive`**: sets `judge_mode = mode`, clears `spj_code = ''`, **preserves** any valid enabled non-empty `spj_language` (e.g., `'C++ 20 With O2'` stays `'C++ 20 With O2'`), calling `ensureDefaultSpjLanguage()` only if blank/invalid!
  - `load()` hydration order:
    1. Hydrate `draft.value = problemWrite(detail.data.value)`.
    2. Capture `initialChecker.value = checkerSnapshot.value` **before** calling `ensureDefaultSpjLanguage()` — so an existing valid SPJ problem (`spj_language = 'C++ 17'`) remains unchanged (`initialChecker === checkerSnapshot`, no forced recompile), whereas an existing broken SPJ problem with blank `spj_language` gets filled with `'C++ 11'` and cleanly requires verification before saving!
    3. Call `ensureDefaultSpjLanguage()`.
  - Reactive watcher on `[() => draft.value.judge_mode, () => draft.value.spj_language, spjLanguages]` invokes `ensureDefaultSpjLanguage()` — covering BOTH async orderings (`languages` before `detail` and `detail` before `languages`) AND same-component problem switching (`id` changes from a filled SPJ problem to a blank-language SPJ problem).
  - Compile (`verifyChecker`) and save (`saveAdminProblem`) always transmit the canonical language name (`'C++ 11'`, `'C++ 20 With O2'`, etc.), while `ProblemJudgeSettings.vue` displays `formatLanguageName(name)` (`'C++'`, etc.).

### 3.2 Exact Byte / Codepoint / NUL Parity (`problemEditor.ts`)
- Helper functions matching Rust `service.rs` verbatim:
  - `codepointLen(s: string) = Array.from(s).length` (handles non-BMP emoji / CJK identical to Rust `str::chars().count()`).
  - `utf8Bytes(s: string) = new TextEncoder().encode(s).length` (identical to Rust `str::len()`).
  - `hasNul(s?: string | null) = Boolean(s?.includes('\0'))`.
- `saveIssue` checks every field format rule before submission:
  - `title`: trimmed `codepointLen` in `1..=128`, `!hasNul(title)`.
  - `display_id`: optional; if trimmed non-empty, `/^[A-Za-z0-9_-]{1,32}$/` and `!hasNul`.
  - `visibility`: `1 | 2`.
  - `time_limit_ms`: integer `100..=30000`.
  - `memory_limit_mb` / `stack_limit_mb`: integer `16..=2048`.
  - `examples`: `<= 20` items; for each item, `utf8Bytes(input) <= 65536`, `utf8Bytes(output) <= 65536`, `!hasNul(input)`, `!hasNul(output)`.
  - `description` / `input_desc` / `output_desc` / `hint`: `!hasNul`.
  - `tag_ids`: `<= 20`; `language_ids`: `1..=50` (defensively intersected with enabled `languages.data` once loaded in edit mode).
  - `spj_code`: `utf8Bytes(spj_code) <= 65536`, `!hasNul`; `spj_language`: `codepointLen <= 16`, `!hasNul`.

---

## 4. Single-Container Global TopCenter PrimeVue Toast Architecture (Item 4)

### 4.1 One Shared TopCenter `<Toast>` Container (Zero Overlap with Session Recovery)
- **Problem with dual stacks**: Mounting two independent `<Toast position="top-center" />` instances (`App.vue` + `SessionAlerts.vue`) causes fixed-position overlap on both narrow mobile and desktop viewports, obscuring the persistent session retry button when an ordinary error toast appears.
- **Design**:
  - Mount **exactly one** `<Toast position="top-center" />` in `frontend/src/app/App.vue` (removing `<Toast />` default top-right, unused `group="bl"`, and the second `<Toast>` inside `SessionAlerts.vue`).
  - Use the default `<Toast position="top-center">` `#message="{ message }"` slot in `App.vue` to render:
    - **Session recovery messages** (`message.data?.kind === 'session-restore' | 'session-logout'`): warning icon + summary + detail + inline PrimeVue `<Button>` (`重试` / `重试退出`) in the **same vertical Toast stack**.
    - **All ordinary messages**: standard PrimeVue severity icon (`success`/`info`/`warn`/`error`), summary, and detail.
  - `SessionAlerts.vue` (kept as a lightweight headless component mounted inside `App.vue` with no template `<Toast>`) stores references to its own active message objects (`restoreMsg`, `logoutMsg`) and removes them individually via `toast.remove(msg)` — **never** calling `toast.removeGroup(...)` so dismissing or resolving a session warning NEVER wipes ordinary operation toasts!
  - Because both share one PrimeVue Toast flex stack, simultaneous session recovery warnings and ordinary errors stack cleanly vertically on both desktop and narrow mobile screens with zero overlap and full clickability.

### 4.2 `useNotify()`, Single-Fire Ownership & Safe 4xx Error Surfacing
- **`frontend/src/shared/notify.ts`**:
  - `useNotify()` wraps PrimeVue `useToast()` with `success`, `info`, `warn`, `error` presets (`life`: 3000 / 3500 / 4500 / 5500 ms).
  - Short-window duplicate suppression (identical `severity + summary + detail` within e.g. 500ms) prevents accidental double-fire.
- **Single-fire ownership rule**:
  - `useAdminAction` and `useAdminQuery` emit the TopCenter error toast by default (with optional `{ notifyError?: boolean }` opt-out when a caller emits a custom contextual error); pages MUST NOT watch `action.error` / `query.error` to emit a second toast for the same failure.
- **`frontend/src/api/errors.ts` & `useAdminError`**:
  - `ApiError` retains trimmed non-empty `readonly serverMessage?: string` ONLY for `400 <= status < 500`; `5xx` omits `serverMessage` so internal errors remain sanitized.
  - `useAdminError` prefers `reason.serverMessage` on `VALIDATION_FAILED` and other 4xx business codes (keeping friendly localized fallbacks when absent).

### 4.3 Preserving Recovery Actions While Removing Layout-Shifting Inline Alerts
- **Removed from page layouts**: all raw `<p role="alert">`, `<p role="status">`, ad-hoc error/success `<div>` banners, and inline action-feedback `<Message>` components across Auth, Portal, Classic, and Admin views.
- **Explicitly preserved (structural UI & recovery controls)**:
  - Fatal Vue render crash boundary (`ErrorState.vue` in `App.vue`).
  - Loading states (`LoadingState.vue`, `ProgressSpinner`, button `:loading`) and `DataTable` `#empty` slots.
  - **Page-level load failure recovery actions** (e.g., `StatusDetail.vue` `重试` & `返回提交列表` buttons, `AccessDenied.vue` back navigation, `ProblemSubmission.vue` polling `重试` button): the failure notification itself fires via TopCenter Toast while the recovery button/navigation action remains accessible in place (without injecting unstyled alert text banners).
  - Multi-line GCC compiler stderr `<pre>` inside `ProblemJudgeSettings.vue` modal (compile success/error status fires via TopCenter Toast).
  - Interactive optimistic-concurrency panels (`SettingsConflict.vue`, `SettingsRepair.vue`; conflict/save notifications fire via TopCenter Toast).
