# Design

## Context

`ContestUserDto` currently contains the account ID, username, nickname and optional student number. Resolve filters out disabled and expired accounts and matches usernames with case-sensitive equality. Participant add and create paths currently call `active_users`, which is also required by collaborator assignment. Existing roster and collaborator data are selected from `user_account`, so status can be computed in those queries without a migration.

## Goals / Non-Goals

**Goals:**

- Carry server-computed disabled and expired status in contest user responses.
- Let participant roster mutations accept any existing account and preserve active-account-only collaborator mutations.
- Resolve identifiers predictably and report unmatched original inputs accurately.
- Define the Gemini-owned frontend behavior and integration checks for the reviewed implementation.

**Non-Goals:**

- Change login, session, authentication or account reactivation behavior.
- Change contest authorization, participant removal semantics, persistence schema or account lifecycle policy.
- Make disabled or expired users eligible for collaborator privileges.

## Decisions

1. Add `is_disabled: bool` and `is_expired: bool` to `ContestUserDto`. Compute `is_disabled` from `user_account.is_disabled` and `is_expired` from `expire_at IS NOT NULL AND expire_at <= NOW()` across EVERY `ContestUserDto` `SELECT` projection (`participants::resolve`, `participants::list`, and `views::admin_detail` collaborators). Existing active, non-expired accounts consequently report `false` for both fields. The calculation belongs on the server so every consumer receives consistent status.
2. Resolve from `user_account` without filtering on disabled or expiration status. Keep the original submitted strings alongside per-entry validated & normalized lookup keys:
   - Validate every entry via `validate_text` (non-empty after trim, length bounds, no NUL/control characters) while keeping the raw original string untouched.
   - Normalize `usernames` by trimming and applying ASCII lowercase (`to_ascii_lowercase()`, consistent with `rhenium-user`), and normalize `student_nos` by trimming while keeping case sensitivity.
   - Query `user_account` with the normalized lookup arrays (`WHERE username = ANY($1) OR student_no = ANY($2) ORDER BY id`) so `matched` is deduplicated by `user_id`.
   - Evaluate unmatched lists independently per column against the normalized lookup values: e.g., `"  Alice  "` matches stored username `alice` and is omitted from `unmatched_usernames`; `"  nobody  "` misses and is returned verbatim as `"  nobody  "` in `unmatched_usernames`; `"  20220001  "` matches `student_no = '20220001'` and is omitted, while `"  999999  "` is returned verbatim as `"  999999  "` in `unmatched_student_nos`. Matching an account via one column MUST NOT suppress an unmatched identifier in the other column.
3. Add a dedicated `existing_users` validation helper that validates requested count, deduplicates and orders IDs, and verifies every requested `user_id` exists in `user_account` under the transaction using `FOR SHARE` (`SELECT id FROM user_account WHERE id = ANY($1) ORDER BY id FOR SHARE`). Use it for `POST /api/admin/contests/{id}/participants` and create `participant_ids`. It must not reject existing accounts based on disabled or expiration status. Keep `active_users` for `PUT /api/admin/contests/{id}/collaborators` and create `collaborator_ids`, retaining disabled/expired rejection and creator exclusion.
4. Keep frontend work within Gemini's ownership after review. `ContestForm.vue` will render username clearly, also show a distinct student number and nickname, present prominent PrimeVue Tags labeled 已禁用 / 已过期, show roster count and filter, fix false-positive unmatched warnings, and block disabled/expired accounts from collaborator selection.
5. Since `ContestUserDto` is in the HTTP OpenAPI surface, backend implementation must regenerate `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` using `make sync-contracts`, review both diffs, then run `make verify-contracts`. Generated contract files are implementation deliverables and are outside this planning-only task.

## Risks / Trade-offs

- [Risk] A participant may be enrolled while unable to authenticate because the account is disabled or expired → Keep authentication and session access checks unchanged. Membership in `contest_user` grants no login/session access; the user must be re-enabled or extended through existing account controls.
- [Risk] Username normalization or per-column unmatched reporting may produce ambiguous results for inputs that match different accounts by different columns → Keep `matched` account results and unmatched lists based on each submitted identifier's own column, and cover mixed-case and cross-column cases in isolated database tests.
- [Risk] New DTO fields affect generated OpenAPI and TypeScript contracts → Synchronize both generated artifacts and require `make verify-contracts` before completion.
- [Risk] Roster status can change after the roster was loaded → Compute status from current account data on each response and refresh roster data through the existing UI flow.

## Migration Plan

No database migration is required. After Level 3 review, implement the backend and its isolated PostgreSQL tests, synchronize and verify generated contracts, then have Gemini implement and validate the frontend. Roll back by reverting the reviewed backend, generated-contract and frontend changes together if the combined behavior fails verification.

## Verification Plan

- Backend tests use an isolated temporary PostgreSQL instance with a private Unix socket and TCP disabled. Cover:
  - existing/absent IDs (`existing_users` with `FOR SHARE`), disabled-only and expired-only participant enrollment, active-only collaborators, and `is_disabled` / `is_expired` DTO projections across resolve, roster list, and contest detail collaborators;
  - trimmed + ASCII-case-insensitive usernames (`"  Alice  "` matches `alice` and is omitted from unmatched; `"  nobody  "` is returned verbatim with spaces in `unmatched_usernames`), trimmed case-sensitive student numbers with verbatim unmatched strings, `matched` deduplication by `user_id`, and cross-column independence;
  - login/session security regression asserting that after a disabled-only account and an expired-only account are resolved and enrolled into `contest_user`, login attempts for both still return the existing rejection and establish no session, while an active collaborator still logs in normally (without modifying authentication logic).
- Gemini runs frontend Vitest coverage for username/student-number/nickname display, inactive badges, roster count/filter, unmatched warnings, and collaborator selection; then runs `vp check` and `vp build`.
- Run `make verify-contracts` after contract generation and `make openspec-check` for the planning change.
- Run `git diff --check` and inspect the final change diff. These local checks do not grant release approval.

## Security Boundary

Enrollment in `contest_user` is roster membership only. It MUST NOT grant login or session access, bypass disabled or expiration checks, or alter authentication/authorization policy. Collaborator assignment through `contest_collaborator` remains restricted to accounts that are enabled and unexpired. Existing login/session controls remain the enforcement boundary until account status is changed through existing mechanisms.
