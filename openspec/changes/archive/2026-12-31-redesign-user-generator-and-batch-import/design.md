# Design

## Context

See [proposal.md](./proposal.md) for motivation and Owner decisions (`Q1–Q4`, room message `f2042c7f` / Item #71).

Key observed baseline constraints in the repository:
- `backend/crates/rhenium-user/src/admin/batch.rs`: PostgreSQL writes already use `UNNEST` bulk inserts inside a single transaction, but lines 106–110 execute `rhenium_auth::hash_password` serially in a `for` loop (`ARGON2_MEMORY_KIB = 19_456`, `ARGON2_TIME_COST = 2`, `ARGON2_PARALLELISM = 1`). In `backend/crates/rhenium-auth/src/password.rs:74–76`, `hash_password` spawns a `tokio::task::spawn_blocking` job per call. Furthermore, pre-hash conflict checking in `batch.rs:97–105` checks only `username`, allowing `email` or `student_no` conflicts to run full password hashing before failing at SQL commit.
- `backend/crates/rhenium-user/src/shared.rs`: Normalization rules are: `username` trimmed + ASCII lowercased (`^[a-z0-9_]{4,20}$`); `email` trimmed + lowercased (empty/whitespace-only treated as absent); `student_no` trimmed with case preserved (empty/whitespace-only treated as absent).
- `frontend/src/features/admin/{userImport.ts,bulkUserResult.ts}`: Currently caps imports at 500 rows, checks only in-batch `username` duplicates (missing `email`/`student_no`), defers `RANDOM_ALPHANUMERIC_10` generation until final submit, and renders a split 50/50 table + 480px `JSON.stringify` `<pre>` in `UserGenerate.vue`. `bulkUserResult.ts:129–201` already implements confirmed-result sensitive export safeguards (second confirmation, `cache: 'no-store'` `/api/users/me` recheck, exact identity match, immediate clear on download, 5-minute TTL) that must be preserved alongside the new draft pre-export flow.

## Goals / Non-Goals

**Goals:**
- Accelerate multi-hundred-user backend hashing via a bounded parallel Argon2id worker pool whose concurrency cap holds strictly even under request timeout, cancellation, or mid-batch failure, while keeping standard Argon2id cost parameters and distinct per-user random salts.
- Detect all full-batch internal duplicates (`username`, `email`, `student_no`) and existing DB conflicts before creating any account across 1–2,000-row client workflows, and execute sequential 100-item chunks bound to an immutable execution snapshot with honest confirmed/failed/unknown/unsubmitted accounting.
- Provide a modern, direct `UserGenerate.vue` UI (rule-based + paste-lines tabs, full-width paginated preview table) and unified `RANDOM_ALPHANUMERIC_10` preview + clearly separated draft pre-import export vs confirmed post-import sensitive export across both generator and spreadsheet import.

**Non-Goals:**
- Lowering Argon2id security parameters or sharing a password hash across users.
- Raising single-request `POST /api/admin/users/import` limit above 500 or adding cross-chunk rollback/saga tables.
- Storing plaintext passwords in browser persistence, server logs, operation audit logs, or HTTP responses.

## Decisions

### 1. Permit-Owned Bounded Parallel Argon2id Hashing Pool (Backend)
- **Choice**:
  - Keep `ARGON2_MEMORY_KIB = 19_456`, `ARGON2_TIME_COST = 2`, `ARGON2_PARALLELISM = 1`, and unique `SaltString::generate(&mut OsRng)` per row (including `OWNER_DEFAULT` and `CUSTOM_UNIFORM` modes).
  - Add an entry point in `rhenium-auth/src/password.rs` (e.g., `hash_password_with_permit(password: String, permit: OwnedSemaphorePermit) -> AppResult<String>`) reusing the existing `hash_password_sync` implementation and moving `permit` **inside** the `tokio::task::spawn_blocking` closure (`let _permit = permit;`) so the permit is held until the blocking Argon2id job actually exits—even if the outer HTTP request times out, disconnects, or is aborted on another row's error.
  - Gate all batch import hashing through a process-wide `static BATCH_HASH_SEMAPHORE: OnceLock<Arc<tokio::sync::Semaphore>>` initialized to `N = std::thread::available_parallelism().map(usize::from).unwrap_or(4).clamp(1, 8)`.
  - Dispatch jobs in a bounded loop: check cancellation / first-error flag before acquiring the next `OwnedSemaphorePermit`, acquire one permit at a time (`semaphore.clone().acquire_owned().await`), spawn the blocking job carrying `(row_index, password, permit)`, and place each completed `(row_index, hash)` into `password_hashes[row_index]` so out-of-order completions strictly preserve 1:1 input ordering. On any error or request cancellation, stop queuing remaining rows immediately and never begin the DB write transaction.
- **Memory & Performance Boundaries (Honest Accounting)**:
  - `N × 19_456 KiB` (up to `~152 MiB` at `N = 8`) is specifically the **batch Argon2id working-memory parameter budget**, NOT total API process RSS (total RSS also includes Rust runtime, HTTP/SQL buffers, and concurrent interactive login/password-change hashing).
  - Expected speedup (hypothesis: multi-core parallel speedup on 100-user and 500-user batches relative to serial hashing) will be measured empirically on the same machine, same build, and same Argon2id policy during verification—never claimed as a hardware-independent guarantee.
- **Alternatives considered**:
  - *Holding permit in outer async task around `hash_password().await`*: Rejected — cancelling/timing out the outer future drops the permit while `spawn_blocking` is still running, allowing concurrent batches to exceed `N`.
  - *Reusing one hash for uniform password modes*: Rejected — weakens hash hygiene by revealing identical credentials across rows.

### 2. Full-Batch Internal Duplicate Validation & Read-Only Preflight `POST /api/admin/users/import/check`
- **Choice**:
  - **Full-batch in-memory deduplication (Frontend, before preflight & before chunking)**: Across all merged rows (from rule generation, paste lines, or multiple uploaded Excel workbooks, up to 2,000 rows), normalize and check duplicates using exact backend-matching rules (`shared.rs`):
    - `username`: trimmed + ASCII lowercased (`^[a-z0-9_]{4,20}$`);
    - `email`: trimmed + lowercased (empty/whitespace-only excluded);
    - `student_no`: trimmed, **case-preserved** (empty/whitespace-only excluded).
    - Mark **every participating row** (e.g., both row 1 and row 101 across chunk boundaries) as `'internal_duplicate'` with explicit field reason (`批内用户名重复` / `批内邮箱重复` / `批内学号重复`), strictly separate from `'db_conflict'` (`库中已存在`). Block preflight/import with zero write requests until all internal duplicates are resolved.
  - **Read-only preflight endpoint `POST /api/admin/users/import/check` (Backend)**:
    - Requires unrestricted `perm::USER_CREATE`, returns `Cache-Control: no-store`, `#[serde(deny_unknown_fields)]`, accepts `1..=2000` items carrying **only** whitelisted identifiers `{ username, email?, student_no? }` (never passwords or profile fields).
    - Validates and normalizes all submitted identifiers identically to `import_users` (returning HTTP 400 `ValidationFailed` for 0 items, >2,000 items, unknown fields, or invalid formats).
    - Queries `user_account` with deduplicated arrays for `username`, non-null `email`, and non-null `student_no`, returning `{ existing_usernames, existing_emails, existing_student_nos }` (sorted, deduplicated subset of submitted identifiers only; zero account IDs, nicknames, roles, hashes, or unrelated rows; zero DB writes or audit logs).
  - **Pre-hash conflict gate in `POST /api/admin/users/import`**:
    - Before invoking the Argon2id pool, check existing `username`, non-null `email`, and non-null `student_no` against `user_account` and return HTTP 409 `UserAlreadyExists` immediately with **zero Argon2id hashes executed**. Database unique constraints inside the transaction remain the authoritative concurrent safety net.

### 3. Draft Pre-Import Export vs Confirmed Post-Import Sensitive Export & Memory Lifecycle
- **Choice**: Strictly separate two export surfaces on **both** `UserGenerate.vue` and `UserImport.vue`, while keeping ordinary metadata JSON/Excel exports strictly non-secret and confirmed-only, and isolating `MANUAL_PER_ROW`, `CUSTOM_UNIFORM`, and `OWNER_DEFAULT` from random credential exports:
  1. **Draft Pre-Import Excel Export (`RANDOM_ALPHANUMERIC_10` only — clearly marked `未创建（草稿）`)**:
     - Enabled only when valid draft rows exist, no import run is active, and `permits('user:create')` holds.
     - Displays an explicit pre-download confirmation/notice stating these accounts are **NOT yet created in the system** and the downloaded file resides outside the application and cannot be recalled.
     - On confirm: runs live `cache: 'no-store'` `GET /api/users/me` verifying exact actor identity and `user:create` permission, imports `xlsx`, and **re-validates session, actor, permission, revision, and non-disposed state after every `await`** before triggering file download (`待导入账号与随机密码_草稿.xlsx`, neutralizing formula prefixes via `excelAccountText`).
     - Preserves the in-memory `rowPasswords` Map so subsequent submission sends the exact exported credentials without re-rolling.
     - **Comprehensive stale-export tracking**: `draftRevision` increments on **any** exported-field change—username, nickname, email, student_no, row add/remove, single/batch password regeneration, **expiry date/time**, or **first-change flag**. When `lastExportedRevision !== null && lastExportedRevision !== draftRevision`, UI displays a clear warning prompting re-export.
  2. **Confirmed Post-Import Sensitive Excel Export (`RANDOM_ALPHANUMERIC_10` only — `已创建账号随机初始值.xlsx`)**:
     - Retains every existing protection from `bulkUserResult.ts`: explicit second confirmation warning that the file lives outside the app, live `cache: 'no-store'` `GET /api/users/me` verifying exact actor identity and `user:create`, exact row-identity matching against confirmed 201 rows only, re-validation of session/actor/revision/TTL after every `await`, and **immediate clearing of transient plaintext credentials once download is initiated**.
     - **Explicit TTL start & full cleanup**: 5-minute TTL starts upon full import completion **or** upon partial/halted run termination (when chunk `k` fails/is unknown and chunks `1..k-1` are confirmed). On TTL expiry, dismissal, mode switch, route leave, session/actor change, permission revocation, or `pagehide`, immediately clear all plaintext `Map`s, reactive state, and DOM bindings, and suppress late in-flight async responses from repopulating plaintext.

### 4. Execution-Bound 100-Item Chunked Submission (`1..=2000` Rows)
- **Choice**:
  - Keep single-request backend cap at `1..=500` (atomic per request); raise frontend generator and merged Excel workbook cap to `2,000` rows; submit sequentially in chunks of `CHUNK_SIZE = 100`.
  - **Immutable Execution Snapshot & Locking**:
    - Starting submission captures `(actorId, runRevision, draftRevision, frozenItems[{ id, username, nickname, email, student_no, password }], policySnapshot)` and immediately locks all editing, regeneration, row deletion, mode switching, and duplicate submit triggers (`busy = true`).
    - Re-validate `(runRevision, currentActor === actorId, permits('user:create'), !disposed)` at **every** async boundary: after `/import/check` resolves, immediately before dispatching each chunk `k`, and immediately after each chunk `k` responds.
    - On route leave, `pagehide`, permission revocation, or actor/session change: halt scheduling any remaining chunks, clear all transient plaintext state, ignore late responses from an in-flight chunk, and never claim an already-dispatched request was rolled back.
  - **Strict Result Verification & Partial/Unknown Accounting**:
    - Only a 201 response matching `bulkResultAccounts` (exact row count, exact normalized usernames, unique positive integer IDs) transitions chunk `k` rows to `'created'`.
    - Definite 4xx failure (409/400/403) marks chunk `k` `'failed'`, marks chunks `k+1..M` `'unsubmitted'`, and halts.
    - Ambiguous failure (network error, 408, 5xx, or unverifiable/mismatched 201) marks chunk `k` `'unknown'`, marks chunks `k+1..M` `'unsubmitted'`, and halts—never inferring ownership from `/import/check`.
    - **Safe Retry**: Retry action selects **only** `'failed'` and `'unsubmitted'` rows (excluding `'created'` and `'unknown'` rows) and re-runs full local validation + `/import/check` as a fresh run.

### 5. Modernized `UserGenerate.vue` & Unified `UserImport.vue` UI
- **Choice**:
  - Replace `UserGenerate.vue`'s legacy 3-column raw textareas + 480px `JSON.stringify` `<pre>` + redundant modal with a clean two-card PrimeVue + TailwindCSS workspace:
    1. Top card: Dual entry mode switch (`按规则批量生成` / `逐行粘贴`) + compact shared `BulkUserSettings` bar (keeping `DatePicker` local calendar/DST rules and `OWNER_DEFAULT` unambiguous non-secret notice).
    2. Bottom card: Full-width paginated preview table (`10/20/50/100` rows/page) showing live counts, inline edit, visible random password column with mask toggle and per-row/batch refresh, inline internal-duplicate vs DB-conflict status tags + one-click conflict removal, clearly separated draft pre-export vs confirmed result export actions, and live chunked import progress bar.
  - Synchronize `UserImport.vue` (Excel upload, up to 2,000 merged rows) to share the same `RANDOM_ALPHANUMERIC_10` preview/password-display/refresh/draft-export, internal duplicate + DB preflight check, and 100-item chunked submission engine while keeping `OWNER_DEFAULT` and `CUSTOM_UNIFORM` safeguards intact.

## Risks / Trade-offs

- **[Risk] Cross-chunk non-atomicity begins at 101 rows (`> CHUNK_SIZE`)** → *Mitigation*: Full-batch internal duplicate validation + `/api/admin/users/import/check` reject conflicts before chunk 1 executes; each 100-item chunk remains strictly atomic in PostgreSQL; mid-run failure halts remaining chunks and explicitly separates confirmed (`1..k-1`), failed/unknown (`k`), and unsubmitted (`k+1..M`) rows, allowing confirmed-only export and safe retry of only failed/unsubmitted rows.
- **[Risk] Request timeout/cancellation leaking Argon2id concurrency slots** → *Mitigation*: `OwnedSemaphorePermit` is moved inside each `spawn_blocking` closure and dropped only when the blocking hash exits; new work stops queuing immediately on error/cancellation.
- **[Risk] Client-side plaintext exposure & stale pre-export files** → *Mitigation*: Explicitly approved by Owner (`Q3`/`Q4`). Draft export is explicitly labeled uncreated with outside-app warning and live `/api/users/me` recheck; any exported field edit (including nickname, student_no, email, expiry, first-change, username, or password) flags stale export; confirmed sensitive export requires second confirmation and clears credentials on download start; all plaintext stays strictly in memory and clears on TTL/navigation/session change/`pagehide` with late-response suppression.
- **[Risk] Draft mutation or session change during async preflight/chunking** → *Mitigation*: Immutable execution snapshot + UI lock during run + re-validation of `(actor, permission, runRevision)` at every async boundary.

## Migration Plan

- No database schema migrations required (`user_account` already enforces unique constraints on `username`, `email`, and `student_no`).
- Contracts: Run `make sync-contracts`, review diff on `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts`, then run `make verify-contracts`.
- Rollback: Pure application-layer code rollback cleanly restores prior behavior with zero schema changes.
