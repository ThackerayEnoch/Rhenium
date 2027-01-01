# Proposal: Batch Remove Contest Participants and Chunk Large Roster Writes

## Why

Following the left-textarea full-target diff roster workflow (`2027-01-01-sync-contest-roster-textarea-diff`), staff frequently update rosters containing several hundred participants. While `POST /api/admin/contests/{id}/participants` already inserts up to 1,000 participants in a single SQL `UNNEST` transaction, participant removal currently only exposes a single-user endpoint (`DELETE /api/admin/contests/{id}/participants/{user_id}`).

Removing 300–500 participants during contest editing currently forces the frontend to send 300–500 sequential HTTP `DELETE` requests, triggering 300–500 database transactions, `FOR UPDATE` locks, `operation_log` rows, cache epoch bumps, Redis invalidations, and an unwieldy concatenated toast message. In addition, the frontend edit save path does not chunk additions exceeding 1,000 users, lacks partial-failure baseline reconciliation when staff modifies the target before retrying, and hides partial-failure progress in the UI.

Owner selected Option A (`5371636a`, `e2f3c876`): add a single-transaction batch participant removal endpoint (keeping the existing single-user `DELETE` endpoint compatible), synchronize OpenAPI/TS contracts, and update the frontend save flow to batch, chunk, reconcile partial failures safely, and render clear visible status summaries.

## What Changes

- **Backend & OpenAPI Contract (Codex — strictly no `frontend/**` edits)**:
  - Add `POST /api/admin/contests/{id}/participants/batch-remove` (reusing `ContestUsersRequest { user_ids: Vec<UserId> }` and `EmptyResponse`) under the existing `CONTEST_UPDATE` permission-prefix router group.
  - Enforce the same authorization boundary as `add` and `remove` (`ContestPolicy::StaffManage`, `lock_access`, `CONTEST_UPDATE`, `require_manage()`) strictly before count validation on deserializable requests; validate `1..=1000` raw `user_ids`, sort & deduplicate, execute a single idempotent `DELETE FROM contest_user WHERE contest_id = $1 AND user_id = ANY($2::bigint[]) RETURNING user_id`, write **1** consolidated `operation_log` entry (recording deduplicated `user_ids`, sorted `removed_user_ids`, and exact server `removed_count`), bump `contest_rel` and `contest_rank` cache epochs once, and invalidate `RedisKey::ContestRank(id)` once after commit.
  - Keep existing `DELETE /api/admin/contests/{id}/participants/{user_id}` intact for backwards compatibility.
  - Register `contest::remove_participants` in `backend/apps/rhenium-api/src/openapi.rs` and regenerate `contracts/openapi.json`.
- **Frontend Consumer & Schema Sync (Gemini direct)**:
  - Run `make sync-contracts` / regenerate and format `frontend/src/api/generated/schema.d.ts`, review generated contract diffs, and verify `make verify-contracts` 6/6.
  - Add `removeContestParticipants(id, user_ids, client)` in `frontend/src/features/admin/contestApi.ts` (keeping `removeContestParticipant` exported for compatibility).
  - Update `useAdminContestForm.save()` in `frontend/src/features/admin/contestForm.ts` and `ContestForm.vue` to:
    - Freeze the target snapshot and lock roster edits while `save()` is in flight;
    - Submit additions and removals in chunks of at most 1,000 `user_id`s, updating the confirmed baseline incrementally after each succeeded chunk;
    - Track unconfirmed/failed chunk IDs in `reconcilePendingIds` (stopping subsequent chunks without auto-resending unknown chunks), and on the next save re-read live server participants before zero-diff short-circuiting—reconciling only `reconcilePendingIds` so reverted targets and lost-response commits converge accurately without deleting unrelated users added by concurrent admins;
    - Keep `EmptyResponse` honest request-coverage wording (`已确认添加/移除请求覆盖 N 人`, never claiming exact DB affected row counts) and render a visible, persistent partial-failure/unconfirmed summary alert in `ContestForm.vue` detailing confirmed, failed/unconfirmed, and skipped counts (without emitting conflicting success toasts);
    - Guard create-mode `participant_ids > 1000` locally before sending `createAdminContest`.
  - Update and expand `frontend/src/themes/classic/pages/admin/contest/ContestForm.test.ts` to cover all batch-remove, chunking, partial-failure reconciliation, visible summary UI, and create-mode guard scenarios.
- **Deployment & Rollback Order**:
  - Deploy **backend first**, then **frontend** (old backend does not recognize `/batch-remove`).
  - Roll back **frontend first** (legacy single-user `DELETE` stays mounted on new backend), then **backend**.

## Non-Goals

- No database schema migration (`contest_user` and `operation_log` schemas are unchanged).
- No removal or breaking change to `DELETE /api/admin/contests/{id}/participants/{user_id}` or `POST /api/admin/contests/{id}/participants` (`EmptyResponse` preserved on both).
- No single-transaction combined add+remove replacement endpoint (Option B was explicitly deferred in favor of Option A).

## Impact

- Backend (Codex):
  - `backend/crates/rhenium-contest/src/contest/mod.rs`
  - `backend/crates/rhenium-contest/src/contest/roster_routes.rs`
  - `backend/crates/rhenium-contest/src/contest/participants.rs`
  - `backend/crates/rhenium-contest/tests/contest_core.rs`
  - `backend/apps/rhenium-api/src/openapi.rs`
  - `contracts/openapi.json`
- Frontend (Gemini):
  - `frontend/src/api/generated/schema.d.ts`
  - `frontend/src/features/admin/contestApi.ts`
  - `frontend/src/features/admin/contestForm.ts`
  - `frontend/src/themes/classic/pages/admin/contest/ContestForm.vue`
  - `frontend/src/themes/classic/pages/admin/contest/ContestForm.test.ts`
- OpenSpec:
  - `openspec/changes/batch-remove-contest-participants/**`
