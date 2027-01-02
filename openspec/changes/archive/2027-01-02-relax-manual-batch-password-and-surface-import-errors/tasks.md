# Tasks

## 1. Backend `MANUAL_PER_ROW` Technical Guardrails & Tests (Owner: `bot:GPT`)

- [x] 1.1 Update `backend/crates/rhenium-user/src/admin/import.rs` to replace strong password validation on `InitialPasswordMode::ManualPerRow` with `validate_manual_password` (trimmed non-empty, `<= 128` Unicode characters, no `char::is_control`, rejecting case-insensitive trimmed `reset`), while keeping `OWNER_DEFAULT`, `CUSTOM_UNIFORM`, `RANDOM_ALPHANUMERIC_10`, omitted legacy mode, and batch `initial_password` conflict rejection unchanged; add unit tests covering weak/short/numeric/space/non-ASCII/128-char acceptance and empty/whitespace/control-char/129-char/`reset`/` reset ` rejection without credential echo. Verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-user --locked --lib admin::import::tests`.
- [x] 1.2 Update `backend/apps/rhenium-api/tests/part4_admin_users_and_online.rs` (`verify_manual_import`) and `backend/crates/rhenium-user/tests/admin_bulk.rs` to cover `MANUAL_PER_ROW` weak-password creation, Argon2id verification/login with weak manual passwords, strong-password enforcement when `need_change_password = true` user invokes `PUT /api/users/me/password/first`, guardrail rejections (missing, whitespace-only, control chars, 129 chars, `reset`, ` reset `, batch `initial_password`) with `assert_no_credentials`, and unchanged strong-password enforcement on `CUSTOM_UNIFORM` / `OWNER_DEFAULT` / `RANDOM_ALPHANUMERIC_10` / legacy mode. Verify compilation with `cargo test --manifest-path backend/Cargo.toml -p rhenium-user -p rhenium-api --locked --no-run` and run non-ignored tests plus isolated PG tests if `DATABASE_URL` is available (report honestly if skipped).

## 2. Frontend 4xx Error Surfacing & `MANUAL_PER_ROW` UX Alignment (Owner: `Gemini`)

- [x] 2.1 Update `frontend/src/features/admin/userImport.ts` to format backend 4xx `ApiError.serverMessage` (with safe `INITIAL_PASSWORD_MODE_UNAVAILABLE` / `useAdminError()` code fallbacks, 401 session invalidation safety, and 5xx sanitization) across chunk import failure (`save()`), submit-time preflight rethrow (`save()` outer catch without clobbering `serverMessage`), and manual conflict check (`runPreflight()`); export `validateManualPassword` (non-empty, `<= 128` Unicode code points, no C0/DEL/C1 control chars, not case-insensitive trimmed `reset`, zero password echo) and apply it in `parseGeneratorLines` and `retryManualWithPasswords`. Verify with `cd frontend && pnpm exec vp test run src/features/admin/userImport.test.ts`.
- [x] 2.2 Update `frontend/src/themes/classic/pages/admin/user/UserGenerate.vue` (`MANUAL_PER_ROW` helper copy explaining relaxed manual password rules and post-load clearing) and `frontend/src/themes/classic/pages/admin/user/BulkUserPreview.vue` (add `role="alert"` on halted error reason display), and add regression tests in `frontend/src/features/admin/userImport.test.ts`, `frontend/src/themes/classic/pages/admin/user/UserGenerate.test.ts`, and `frontend/src/themes/classic/pages/admin/user/UserImport.test.ts` covering: backend 4xx `serverMessage` display in toast and halted banner for chunk failures and preflight failures on both generate and import pages, fallback when 4xx omits `message`, 5xx sanitization, and `MANUAL_PER_ROW` weak-password acceptance plus guardrail rejections without echoing plaintext. Verify with `cd frontend && pnpm exec vp test run src/features/admin/userImport.test.ts src/themes/classic/pages/admin/user/UserGenerate.test.ts src/themes/classic/pages/admin/user/UserImport.test.ts`.

## 3. Verification & Quality Gates

- [x] 3.1 Run full repository quality gates from `Rhenium/` and verify zero regressions or unintended contract drift:
  - `make fmt-check`
  - `make check` (runs workspace Clippy `--all-targets -D warnings`, workspace Rust tests, `./scripts/verify-contracts.sh`, and frontend `pnpm run check && pnpm run test`)
  - `make openspec-check` (`pnpm exec openspec validate --all --strict` and `pnpm exec openspec validate --archived`)
  - `cd frontend && pnpm run build`
  - Known baseline debt / environment notes: `#[sqlx::test]` integration tests marked `#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]` (including `part4_admin_users_and_online` and `admin_bulk`) do not execute under default `cargo test --workspace` without a disposable PostgreSQL/Redis instance; run them explicitly against a disposable test database when available or report their unexecuted status honestly.

## Workflow follow-up

- Obtain `PLAN_APPROVED` from `bot:GPT6.3` and explicit Level 3 pre-implementation approval from Owner before editing any source or test files.
- Submit completed implementation for `bot:GPT6.3` independent `FINAL_APPROVED` audit before marking tasks done.
- Only after `FINAL_APPROVED`, full quality gates, and explicit Owner approval, sync specs (`openspec-sync-specs`), archive (`openspec-archive-change`), and create the scoped local `git commit` (without touching unrelated working-tree files or pushing unless requested).
