# Tasks

## 1. Backend & Contracts (Codex)

- [x] 1.1 Add server-computed `is_disabled` and `is_expired` fields to EVERY `ContestUserDto` `SELECT` projection (`participants::resolve`, `participants::list`, and `views::admin_detail` collaborators); verify resolved, roster, and collaborator DTO tests cover status values.
- [x] 1.2 Update identifier resolution to include inactive accounts while preserving original submitted strings alongside paired normalized lookup keys (trimmed + ASCII-lowercase `usernames`, trimmed case-sensitive `student_nos`), deduplicating `matched` by `user_id` and evaluating unmatched lists independently per column returning original raw strings verbatim (e.g. `"  Alice  "` matches `alice` and is omitted; `"  nobody  "` returns verbatim; cross-column hits do not suppress the other column's unmatched entries); verify with isolated PostgreSQL tests.
- [x] 1.3 Add `existing_users` (`SELECT id FROM user_account WHERE id = ANY($1) ORDER BY id FOR SHARE`) for participant add and create paths while retaining `active_users` for collaborator replacement and create; verify isolated PostgreSQL tests accept disabled-only and expired-only participants and reject disabled/expired collaborators and nonexistent users.
- [x] 1.4 Add isolated PostgreSQL security regression coverage verifying that after disabled-only and expired-only accounts are resolved and enrolled into `contest_user`, their login attempts still return the existing rejection and establish no session while an active collaborator still logs in normally (without modifying authentication logic).
- [x] 1.5 Regenerate and review `contracts/openapi.json` and `frontend/src/api/generated/schema.d.ts` with `make sync-contracts`, then verify with `make verify-contracts`.
- [x] 1.6 Run backend contest (and login-rejection regression) tests using isolated temporary PostgreSQL with a private socket and TCP disabled; record exact command and result in implementation delivery.

## 2. Frontend (Gemini direct)

- [x] 2.1 Update `ContestForm.vue` to show username, distinct student number and nickname, prominent 已禁用 / 已过期 PrimeVue Tags, and roster count/filter; verify with focused frontend Vitest coverage.
- [x] 2.2 Fix `resolveCollaborators` unmatched warnings per identifier column and prevent disabled/expired users from collaborator selection; verify mixed-identifier and inactive-account cases with frontend Vitest.
- [x] 2.3 Run `vp check` and `vp build`, and confirm the UI consumes the synchronized generated contract fields.

## 3. Integration Verification

- [x] 3.1 Run `make verify-contracts` and `make openspec-check`; verify both pass against the completed backend and frontend changes.
- [x] 3.2 Review the complete diff to confirm login/session enforcement is unchanged, collaborator restrictions remain active-only, all requested tests are present, and no frontend files were edited by Codex.
