# Proposal

## Why

The classic admin account generator currently splits into raw textareas and a half-screen JSON dump, hides browser-generated random passwords until after database submission, and caps client imports at 500 rows. Meanwhile, `POST /api/admin/users/import` hashes Argon2id passwords serially in a single loop, which can approach the 30-second HTTP timeout for multi-hundred-user batches, and pre-hash conflict checking omits email and student-number collisions. Administrators routinely provision hundreds to over a thousand accounts per cohort and need a modern, direct UI with pre-import Excel export of browser-generated credentials and reliable high-throughput batch importing.

## What Changes

- **Modernize account generator & unify random-password preview/export (BREAKING update to prior preview-hidden / confirmed-only export rules)**:
  - Redesign `UserGenerate.vue` into a clean PrimeVue + TailwindCSS workspace with dual input tabs (**rule-based batch generation** and **paste lines**), a compact policy bar, and a full-width paginated preview table (removing the half-screen raw JSON `<pre>` and redundant second preview modal).
  - In `RANDOM_ALPHANUMERIC_10` mode on **both** the account generator and Excel import pages, immediately generate 10-character browser random passwords (`crypto.getRandomValues`, excluding `0/O/o/1/I/l`), display them in the preview table (with mask toggle and single/batch regeneration), allow clearly labeled **draft (uncreated) pre-import Excel export** with stale-export detection on any exported field change, and preserve existing **confirmed-result sensitive export** protections (second confirmation, live no-store `/api/users/me` recheck, exact identity match, immediate clear on download, and 5-minute TTL).
  - Keep `OWNER_DEFAULT` credential-free, keep `MANUAL_PER_ROW`/`CUSTOM_UNIFORM` isolated from random credential exports, and keep transient client plaintext strictly in memory.
- **Optimize large-scale user import (up to 2,000 rows per client workflow)**:
  - **Backend**: Add read-only preflight endpoint `POST /api/admin/users/import/check` (`user:create`, 1–2,000 whitelisted identifiers, `Cache-Control: no-store`, returning only matching existing normalized identifiers). Upgrade `POST /api/admin/users/import` (keeping 1–500 atomic transaction cap) to pre-check `username`, `email`, and `student_no` conflicts before hashing (zero hashes on conflict) and run Argon2id hashing with an owned semaphore permit held inside each blocking job until exit (`min(available_parallelism, 8)`, unique random salt per user).
  - **Frontend**: Raise generator and merged multi-workbook import limit to 2,000 rows, validate full-batch cross-chunk internal duplicates (username, email, student_no) using backend-matching normalization before preflight, run `/api/admin/users/import/check`, and submit sequentially in 100-item chunks bound to an immutable execution snapshot with live progress and explicit confirmed / failed / unknown / unsubmitted accounting.

## Capabilities

### New Capabilities
<!-- None; all changes extend existing user-admin-management and classic-admin-users capabilities. -->

### Modified Capabilities
- `user-admin-management`: Add `POST /api/admin/users/import/check` preflight conflict check (1–2,000 items), add pre-hash email/student-number conflict rejection and permit-owned bounded parallel Argon2id hashing on `POST /api/admin/users/import`, and permit transient in-memory browser-side random credential preview/draft export while keeping server responses, logs, and `OWNER_DEFAULT` credential-free.
- `classic-admin-users`: Replace legacy 3-column/JSON-pane account generator requirements with the modernized dual-entry workspace, add visible browser-generated random passwords and clearly separated draft pre-import vs confirmed post-import Excel export (synchronized across generator and Excel import), raise client capacity to 2,000 rows with full-batch internal duplicate detection, DB preflight conflict highlighting, and execution-bound 100-item chunked submission.

## Out of Scope

- Changing Argon2id cost parameters (`m=19456, t=2, p=1`) or reusing hashes across users.
- Raising single-transaction `/api/admin/users/import` limit above 500 or introducing multi-chunk cross-request rollback/saga tables.
- Persisting plaintext passwords in browser storage, server logs, operation audit logs, or HTTP responses.
- Modifying user listing, role assignment, or non-bulk user creation/reset endpoints.

## Impact

- **Backend**: `backend/crates/rhenium-auth/src/password.rs`, `backend/crates/rhenium-user/src/admin/{mod.rs,dto.rs,batch.rs}`, `backend/apps/rhenium-api/src/openapi.rs`, tests (`admin_bulk.rs`, `admin_routes.rs`, `openapi/tests.rs`).
- **Contracts**: `contracts/openapi.json`, `frontend/src/api/generated/schema.d.ts` (updated via `make sync-contracts` and verified via `make verify-contracts`).
- **Frontend**: `frontend/src/features/admin/{api.ts,userImport.ts,bulkUserSettings.ts,bulkUserResult.ts}`, `frontend/src/themes/classic/pages/admin/user/{UserGenerate.vue,UserImport.vue,BulkUserSettings.vue,BulkUserResult.vue}` and tests (`UserGenerate.test.ts`, `UserImport.test.ts`).
- **Specs**: `openspec/specs/user-admin-management/spec.md`, `openspec/specs/classic-admin-users/spec.md`.
