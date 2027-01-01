# Design: Batch Contest Participant Removal and Chunked Save

## Context

`backend/crates/rhenium-contest/src/contest/participants.rs` already implements single-transaction bulk enrollment (`add`, max 1,000 users via `UNNEST($2::bigint[])`), while removal only supports one user per request (`remove`). On the frontend, `contestForm.ts` `save()` loops sequentially over `removals` calling `removeContestParticipant` once per user, sends all `pendingAdditions` in one unchunked request, computes diff only against the initial loaded baseline (failing to reconcile partial success or lost responses if staff edits the target before retrying), and only displays `saved` via a success toast when `completed === true`.

## Decisions

### 1. Endpoint Path, Method, and Schema Reuse
- **Route**: `POST /api/admin/contests/{id}/participants/batch-remove`
- **Why `POST` + `/batch-remove`**:
  - Matches existing Rhenium batch action convention (e.g., `POST /api/admin/errors/resolve-batch`).
  - Avoids HTTP `DELETE` request-body proxy/client incompatibilities and has zero path ambiguity with `DELETE /api/admin/contests/{id}/participants/{user_id}`.
  - Reuses existing `ContestUsersRequest { pub user_ids: Vec<UserId> }` and `EmptyResponse` (`ApiResponse<()>`) with zero new schema sprawl and zero breaking change to existing `add_participants` / `remove_participant` responses.
- **Router mounting**: Mounted in `contest::admin_routes` inside the exact same `gated_permission_prefix(..., perm::CONTEST_UPDATE)` block as `add_participants` and `remove_participant`.
- **OpenAPI registration**: Export `remove_participants` from `roster_routes.rs` (re-exported via `contest::*`) and register `contest::remove_participants` in `backend/apps/rhenium-api/src/openapi.rs` so `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` stay strictly synchronized (`make verify-contracts`).

### 2. Authorization Order, Validation, and Single-Transaction Execution (`participants::remove_many`)
- For any deserializable `ContestUsersRequest` (syntactically invalid JSON/types are rejected earlier by Axum's `Json` extractor as standard across all JSON endpoints), execute checks in the exact same order as `participants::add` so unauthenticated/unauthorized callers never receive a 400 count-validation error before 401/403 rejection:
  1. Router middleware `gated_permission_prefix(..., perm::CONTEST_UPDATE)`
  2. `ContestPolicy::StaffManage.cached(Some(audit.actor), id).await?;`
  3. Begin transaction `let mut tx = pool.begin().await?;`
  4. `let (access, principal) = lock_access(&mut tx, id, audit.actor).await?;` (acquires `FOR UPDATE` on the contest row and re-validates live actor permissions/status in-transaction)
  5. `PolicyGuard::require_permission_prefix(&principal, perm::CONTEST_UPDATE)?;`
  6. `access.role(Some(&principal)).require_manage()?;` (allows `FullManage` and `Collaborator`; rejects `Viewer` and non-owner staff with `403 PermResourceOwnershipRequired`)
- **Input validation & deduplication**:
  - Check raw slice length `if !(1..=1000).contains(&users.len())` **before** deduplication (rejecting `0` IDs as well as `1,001` raw IDs even when all entries are duplicates of one ID) with `validation_error("待移除用户数量必须在 1 至 1000 之间")`.
  - Clone, `sort_unstable()`, and `dedup()` `users` for deterministic SQL binding and audit logging.
- **Idempotent single-SQL contest-scoped delete**:
  - Run `DELETE FROM contest_user WHERE contest_id = $1 AND user_id = ANY($2::bigint[]) RETURNING user_id`, sort `removed_ids` deterministically.
  - Strictly scoped to `contest_id = $1` (never touches rows belonging to other contests); non-enrolled or nonexistent `user_id`s do not fail the batch (even when `removed_ids` is empty), matching legacy single-user `DELETE` idempotency.
- **Single atomic audit & post-commit cache invalidation**:
  - Write **1** `operation_log` record inside the same transaction (`op_type = "DELETE"`, `target_type = "CONTEST"`, `target_id = Some(id.get())`, `summary = "批量移除竞赛选手"`, `detail = {"user_ids": users, "removed_user_ids": removed_ids, "removed_count": removed_ids.len()}`). `removed_count` always reflects the exact server deleted row count (`removed_ids.len()`), including `0` on all-non-enrolled batches.
  - Call `bump_cache_epoch(&mut tx, "contest_rel", id.get())` once and `bump_cache_epoch(&mut tx, "contest_rank", id.get())` once inside the same transaction.
  - If `operation_log` or `cache_epoch` write fails, the transaction rolls back the entire `DELETE` chunk and `cache.invalidate_many(&[RedisKey::ContestRank(id)])` is **not** called.
  - Only after `tx.commit()` succeeds, call `cache.invalidate_many(&[RedisKey::ContestRank(id)])` once.
- **Backwards compatibility**: Keep `DELETE /api/admin/contests/{id}/participants/{user_id}` and `participants::remove` completely unchanged.

### 3. Frontend Chunked Save, Partial-Failure Reconciliation, and Visible Status Summary
- Add `removeContestParticipants(id, user_ids, client)` in `frontend/src/features/admin/contestApi.ts` while retaining `removeContestParticipant` export.
- In `frontend/src/features/admin/contestForm.ts` and `ContestForm.vue`:
  - Define `PARTICIPANT_WRITE_CHUNK_SIZE = 1000`.
  - **Freeze snapshot & lock roster during save**:
    - While `action.busy.value` is `true`, disable `#contest-roster`,「解析名单」,「重置名单」, and right-hand checkboxes in `ContestForm.vue` (and guard `setParticipantSelected` / `resolveParticipants` / `resetParticipants` against `action.busy.value`).
    - At the start of `save()`, capture immutable `selectedSnapshot = new Set(participantIds.value)` and `targetContestId = contestId`.
  - **Create mode (`contestId === undefined`)**:
    - Because `POST /api/admin/contests` enforces `participant_ids.len() <= 1000` in one transaction (`service.rs:150`), if `accessMode !== 'public'` and `selectedSnapshot.size > PARTICIPANT_WRITE_CHUNK_SIZE`, block locally before calling `createAdminContest` with `saveField = 'roster'` and a clear message (`创建比赛单次最多直接导入 1000 名参赛者，超出部分请在创建后进入编辑页继续添加。`), sending zero requests.
  - **Edit mode incremental baseline updates & `reconcilePendingIds`**:
    - Maintain `reconcilePendingIds = new Set<number>()` (cleared on `load()` and after a verified reconciliation).
    - **Before deciding there is zero roster diff**: check `const needsRosterSync = reconcilePendingIds.size > 0 || additions.length > 0 || removals.length > 0`.
    - When `needsRosterSync` is `true`:
      1. Fetch live server participants: `const latestList = await listContestParticipants(contestId, client)`.
         - If this re-read fails, keep `reconcilePendingIds` intact, do NOT report success, and show an explicit error so the user can retry without silent data loss.
      2. Reconcile `participants.value` **strictly for IDs in `reconcilePendingIds`** against `latestList`:
         - If `id ∈ reconcilePendingIds` is now present in `latestList` and missing from `participants.value`, insert that user into `participants.value` (an unconfirmed add actually committed on server).
         - If `id ∈ reconcilePendingIds` is now absent from `latestList` and present in `participants.value`, remove that user from `participants.value` (an unconfirmed remove actually committed on server).
         - **Concurrent admin safety**: Unrelated users added by another admin (`id ∈ latestList`, `id ∉ participants.value`, `id ∉ reconcilePendingIds`) are **never** added to `participants.value` and therefore never scheduled for removal!
      3. Clear `reconcilePendingIds.clear()` only after reconciling against `latestList`.
      4. Recompute exact `pendingAdditions = [...selectedSnapshot].filter(id => !reconciledBaselineIds.has(id) && !latestIds.has(id))` and `pendingRemovals = [...reconciledBaselineIds].filter(id => !selectedSnapshot.has(id) && latestIds.has(id))`.
      5. Execute addition chunks (`<= 1,000` each) via `addContestParticipants`, then removal chunks (`<= 1,000` each) via `removeContestParticipants`:
         - Immediately after each addition chunk resolves: merge those chunk users (from `participantOptions`) into `participants.value` and increment `confirmedAddCoverage += chunk.length`.
         - Immediately after each removal chunk resolves: filter those chunk IDs out of `participants.value` and increment `confirmedRemoveCoverage += chunk.length`.
         - If any chunk throws (either a definitive server rejection or an unconfirmed network timeout / lost response):
           - Record that chunk's IDs in `reconcilePendingIds` (do NOT auto-resend unknown chunks, and immediately stop all remaining chunks!).
           - Compute exact `skippedAddCount` / `skippedRemoveCount` for chunks never sent.
           - Classify failure strictly by **whether non-commit can be proven**, not merely `instanceof ApiError`:
             - **Provably rejected (display「失败」)**: `reason instanceof ApiError && [400, 401, 403, 404, 405, 409, 422, 429].includes(reason.status)` (business validation, auth/permission, conflict, or pre-handler rejection).
             - **Outcome uncertain (display「结果待核对」)**: everything else — including real backend HTTP `408` (`ServiceUnavailable` timeout JSON returned by `http.rs`), all `5xx` responses (e.g., `500`, `502`, `503`, gateway `504`), network disconnects, dropped/aborted responses, or unparseable responses, because DB commit may already have succeeded before the timeout/error returned.
           - In **both** classifications, stop all remaining chunks immediately, do not auto-resend, record the chunk's IDs in `reconcilePendingIds` so the next Save re-reads live server state before computing remaining delta, and omit any conflicting green success toast.
  - **Honest request-coverage wording & visible failure/partial-progress UI**:
    - Because both endpoints return `EmptyResponse` (`ON CONFLICT DO NOTHING` on add; idempotent `DELETE` on remove), frontend wording **always** states request coverage rather than exact affected DB row counts:
      - `已确认添加请求覆盖 ${confirmedAddCoverage} 人`
      - `已确认移除请求覆盖 ${confirmedRemoveCoverage} 人`
    - Expose reactive `saveOutcome` rendered as a persistent, visible `role="alert"` panel near the Save button in `ContestForm.vue` whenever a save fails or completes partially (cleared on the next save start or successful completion/reload):
      - Displays distinct visible lines for: **已确认** (`confirmed` steps/coverage), **失败或结果待核对** (distinguishing definitive rejection vs unconfirmed timeout needing re-save reconciliation), and **未执行** (remaining skipped add/remove request coverage when > 0).
      - When `completed === false`, do **NOT** emit a contradictory green `notify.success(...)` toast; rely on the error/warning toast plus the persistent visible `saveOutcome` panel.

### 4. Deployment & Rollback Ordering
- **Deploy order**: Roll out **backend first**, verify `POST /api/admin/contests/{id}/participants/batch-remove` is live, then deploy **frontend**. Deploying frontend before backend would cause edit-mode removals to hit 404/405 on the old backend.
- **Rollback order**: Roll back **frontend first** (reverts cleanly to legacy `DELETE /api/admin/contests/{id}/participants/{user_id}`, which remains mounted on the new backend), then roll back **backend** if needed.

## Risks & Mitigations

| Risk | Mitigation |
| --- | --- |
| Oversized payload DoS via 1,001+ duplicate IDs in `batch-remove` | Validate `1..=1000` on raw `users.len()` before deduplication. |
| Auth oracle returning 400 before 401/403 on deserializable unauthorized requests | Enforce router permission-prefix middleware, `ContestPolicy::StaffManage`, `lock_access`, `CONTEST_UPDATE`, and `require_manage()` strictly before validating `users.len()`. |
| Audit or cache-epoch write failure leaving partial deletes or stale invalidation | Single PostgreSQL transaction wraps `DELETE`, `operation_log`, and both `cache_epoch` bumps; Redis invalidation runs strictly after `tx.commit()`. |
| Partial success followed by target edit/revert or lost response causing stale baseline skip | Incremental baseline updates per confirmed chunk + `reconcilePendingIds` forced re-read before zero-diff check, reconciling only pending IDs so unrelated concurrent admin additions are never deleted. |
| Misleading "deleted N rows" claims or invisible partial-failure feedback | Honest request-coverage wording matching `EmptyResponse` + persistent visible `saveOutcome` alert panel in `ContestForm.vue` (no conflicting success toast on failure). |
| Frontend deployed ahead of backend | Documented & enforced backend-first deploy / frontend-first rollback order; legacy single-user `DELETE` preserved. |
| Division of labor violation | Codex edits only backend files and `contracts/openapi.json`; Gemini runs `make sync-contracts` / reviews generated diffs and edits all `frontend/**` files directly. |
