# Proposal: Sync Contest Roster Textarea with Full-Target Diff

## Why

When editing an existing contest in the Classic admin form (`ContestForm.vue`), the left-hand participant roster textarea currently opens empty and clicking「解析名单」only appends newly matched users to the right-hand selection. To remove students or replace a roster from a spreadsheet column, staff must hunt through individual right-hand cards and uncheck them one by one.

Owner requested (`c0580ecd`, approved `0d6dbc73`) displaying existing participants' usernames directly in the left-hand textarea and determining roster additions and removals by diffing the resolved target list against the contest's existing participants.

## What Changes

- **Frontend-only change (zero backend, database, or OpenAPI contract edits)**:
  - Prefill the left-hand roster textarea (`#contest-roster`) with existing participants' `username` (one per line) whenever an existing contest (or copied contest) roster is loaded or reset.
  - Change「解析名单」(`resolveParticipants`) from additive-only two-pass append to **chunked dual-column full-target synchronization** against the left-hand textarea:
    - Capture a monotonic resolve sequence (`resolveEpoch`) and the parsed input signature before issuing any network request; discard stale, out-of-order, mid-flight-edited, or post-reset/load/checkbox responses atomically so outdated responses never clear dirty state or overwrite confirmed targets.
    - Query both `usernames` (tokens ≤ 64 chars) and `student_nos` (tokens ≤ 32 chars) in chunks of ≤ 500 tokens (staying within the backend's 1,000-identifier combined request limit), so cross-column identifiers (such as a numeric username matching another user's student number) resolve deterministically without shadowing.
    - Resolving a non-empty list replaces the target `participantIds` with the deduplicated matched `user_id`s while keeping server-baseline existing participants visible in the right-hand list as unchecked「待移除」cards.
    - Resolving an empty textarea skips the resolve API call, clears target `participantIds` to `[]`, and marks all server-baseline participants as「待移除」.
    - Compute additions and removals strictly by `user_id` (so replacing a username with the same account's `student_no` or different ASCII case produces zero diff).
  - Display clear diff feedback in the right-hand roster panel during edit mode (`目标 X 人 · 新增 A · 将移除 B`, plus prominent「待新增」/「待移除」badges) and surface an inline warning banner when unmatched identifiers coexist with pending changes/removals.
  - Keep right-hand checkbox toggles synchronized with the left-hand textarea using a **token → `user_id` mapping** that verifies the rewritten textarea preserves the exact target `user_id` set (canonically rewriting collateral users when lossless, preserving unrelated/unmatched tokens, and explicitly blocking with an ambiguity warning when cross-column collision makes lossless single-user selection impossible).
  - Block direct form submission (`save`) when the roster editor is active and the left-hand textarea has unresolved edits (`rosterDirty`), focusing `#contest-roster` and prompting staff to click「解析名单」first to prevent silent ignored edits or accidental deletions.
- **Documentation & Spec Sync**:
  - Add Level 2 OpenSpec delta under `openspec/changes/sync-contest-roster-textarea-diff/specs/contest-lifecycle-and-access/spec.md`.

## Non-Goals

- No backend route, SQL, DTO, or `contracts/openapi.json` / `schema.d.ts` changes (existing `POST /api/admin/contests/users/resolve`, `POST /api/admin/contests/{id}/participants`, and `DELETE /api/admin/contests/{id}/participants/{user_id}` APIs are reused as-is).
- No changes to collaborator active-only enforcement or disabled/expired participant badge rules established in `2026-12-31-fix-contest-roster-resolve-and-display`.
- No bulk-delete backend endpoint in this change (can be added separately if hundreds-of-users mass replacement becomes common).

## Impact

- `frontend/src/features/admin/contestForm.ts`
- `frontend/src/themes/classic/pages/admin/contest/ContestForm.vue`
- `frontend/src/themes/classic/pages/admin/contest/ContestForm.test.ts`
- `openspec/changes/sync-contest-roster-textarea-diff/**`
