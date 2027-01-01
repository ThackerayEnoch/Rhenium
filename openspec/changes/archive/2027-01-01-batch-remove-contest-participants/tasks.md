## 1. Backend Batch Removal Endpoint & OpenAPI Export (Codex — strictly no `frontend/**` edits)

- [x] 1.1 Implement `participants::remove_many` in `backend/crates/rhenium-contest/src/contest/participants.rs`: enforce `ContestPolicy::StaffManage`, `lock_access`, `CONTEST_UPDATE`, and `require_manage()` strictly before validating `1..=1000` raw `user_ids` (pre-dedup), sort & dedup, execute single-SQL contest-scoped `DELETE FROM contest_user WHERE contest_id = $1 AND user_id = ANY($2::bigint[]) RETURNING user_id`, record 1 consolidated `operation_log` entry (`user_ids`, sorted `removed_user_ids`, exact `removed_count`), bump `contest_rel`/`contest_rank` epochs once inside the transaction, and invalidate `RedisKey::ContestRank(id)` once strictly after `tx.commit()`; preserve existing `participants::remove` unchanged.
- [x] 1.2 Add `remove_participants` (`#[utoipa::path(post, path = "/api/admin/contests/{id}/participants/batch-remove", ...)]`) in `backend/crates/rhenium-contest/src/contest/roster_routes.rs`, mount it in `backend/crates/rhenium-contest/src/contest/mod.rs` under `gated_permission_prefix(..., perm::CONTEST_UPDATE)`, and register `contest::remove_participants` in `backend/apps/rhenium-api/src/openapi.rs`.
- [x] 1.3 Regenerate `contracts/openapi.json` via `cargo run --manifest-path backend/Cargo.toml --bin gen_openapi -- --out contracts/openapi.json` (do NOT edit `frontend/**`).
- [x] 1.4 Add router-level auth tests in `backend/crates/rhenium-contest/tests/contest_core.rs` and isolated PostgreSQL integration tests in `backend/crates/rhenium-contest/src/contest/participants.rs` covering:
  - `FullManage` & `Collaborator` batch removal (including boundary `1,000` distinct IDs succeeding);
  - `Viewer` & unrelated staff with `contest:update` rejected with 403 `PermResourceOwnershipRequired` (even when `user_ids` is `[]`);
  - `0` IDs and `1,001` raw IDs (including `1,001` duplicates of a single ID) rejected with 400 `ValidationFailed`;
  - Cross-contest isolation (removing users in contest A leaves same users in contest B intact);
  - Partial-overlap and all-non-enrolled (`removed_count == 0`) idempotency with exact `operation_log.detail.removed_count` + single epoch increment;
  - Transactional rollback on simulated `operation_log` or `cache_epoch` write failure (deleted rows rolled back, Redis not invalidated);
  - Legacy single-user `DELETE /api/admin/contests/{id}/participants/{user_id}` backwards compatibility.
- [x] 1.5 Run `cargo fmt --manifest-path backend/Cargo.toml --check`, `cargo clippy --manifest-path backend/Cargo.toml -p rhenium-contest -p rhenium-api --all-targets -- -D warnings`, `cargo test --manifest-path backend/Cargo.toml -p rhenium-contest`, `cargo test --manifest-path backend/Cargo.toml -p rhenium-api --bin rhenium-api openapi`, and isolated private-socket TCP-disabled temporary PostgreSQL (`LC_ALL=C initdb`, `pg_ctl -o "-c listen_addresses='' -c unix_socket_directories=..."`, `trap cleanup EXIT`, `DATABASE_URL=postgres://postgres@localhost/rhenium_test?host=...`) running `cargo test --manifest-path backend/Cargo.toml -p rhenium-contest -- --ignored`.

## 2. Frontend Contract Sync, Chunked Save & Reconciliation (Gemini direct)

- [x] 2.1 Run `make sync-contracts` (or regenerate + `vp fmt` `frontend/src/api/generated/schema.d.ts`), review all generated contract diffs (`contracts/openapi.json` & `schema.d.ts`), and confirm `make verify-contracts` 6/6 passes cleanly.
- [x] 2.2 Add `removeContestParticipants` in `frontend/src/features/admin/contestApi.ts` (preserving `removeContestParticipant` export), and update `frontend/src/features/admin/contestForm.ts` + `frontend/src/themes/classic/pages/admin/contest/ContestForm.vue`:
  - Lock roster controls while `action.busy.value` is `true` and freeze the target snapshot at save start;
  - Chunk `pendingAdditions` and `pendingRemovals` at `PARTICIPANT_WRITE_CHUNK_SIZE = 1000`, updating `participants` incrementally per confirmed chunk;
  - Track `reconcilePendingIds` on chunk failure/timeout, stop remaining chunks without auto-resending unknown chunks, and on retry re-read `listContestParticipants` before zero-diff checks—reconciling only `reconcilePendingIds` (preserving unrelated concurrent admin additions) and blocking fake success if re-read fails;
  - Use honest request-coverage wording (`已确认添加请求覆盖 N 人` / `已确认移除请求覆盖 M 人`), classify chunk errors strictly by provable non-commit (`ApiError` with status in `{400, 401, 403, 404, 405, 409, 422, 429}` →「失败」; HTTP `408` timeout JSON, all `5xx`/gateway `504`, network errors, and dropped responses →「结果待核对」), render a persistent visible `role="alert"` partial-failure/unconfirmed summary panel in `ContestForm.vue` (confirmed excluding failed/unconfirmed chunk, failure vs pending-verification status, skipped; no conflicting green success toast on failure), and enforce the create-mode `> 1000` local validation guard.
- [x] 2.3 Update and expand `frontend/src/themes/classic/pages/admin/contest/ContestForm.test.ts` to assert:
  - `POST /api/admin/contests/4/participants/batch-remove` for edit removals and >1,000 chunked additions & removals;
  - Add-succeeds / remove-fails followed by (a) retry with same target and (b) retry after reverting target back to baseline (asserting final roster, exact request sequence, no duplicate delete/add);
  - Chunk 2 simulated with real HTTP `408` `ServiceUnavailable` JSON (server committed), gateway HTTP `504` (server committed), and uncommitted HTTP `400` rejection: assert visible DOM shows「结果待核对」for HTTP `408` and `504` and「失败」for HTTP `400`, confirmed count excludes chunk 2, chunk 3 is never sent, no green success toast is emitted, and next Save after re-read confirming commit sends zero resends;
  - Re-read failure on retry blocks fake success; unrelated concurrent admin addition is never scheduled for deletion;
  - Honest request-coverage copy for partial overlap / all-non-enrolled / repeated retry, and create-mode >1,000 guard.

## 3. Verification, Quality Gates & Deployment Readiness

- [x] 3.1 Run `pnpm --dir frontend exec vp check`, `pnpm --dir frontend exec vp test run src/themes/classic/pages/admin/contest/ContestForm.test.ts`, `pnpm --dir frontend exec vp build`, `make verify-contracts`, `make openspec-check`, and `git diff --check`; note backend-first deploy / frontend-first rollback order in delivery summary.
