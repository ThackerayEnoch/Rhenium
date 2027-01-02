# Proposal

## Why

In the batch account generator (`/admin/users/import?mode=generate`), operators selecting `MANUAL_PER_ROW` (手动输入) frequently assign simple per-user initial passwords (such as numeric student IDs or short lab passwords), which are currently rejected by the backend's strong password policy. Worse, when `POST /api/admin/users/import` or `POST /api/admin/users/import/check` returns a 4xx business/validation error (such as password or nickname policy rejection), the shared bulk-import frontend swallows `ApiError.serverMessage` and surfaces only a generic failure message (`请求失败，请稍后重试` / `导入失败`), hiding the real cause from operators.

## What Changes

- **Level 3 security/contract change — relax password complexity policy exclusively for `MANUAL_PER_ROW` batch import**:
  - `POST /api/admin/users/import` with `initial_password_mode = MANUAL_PER_ROW` no longer enforces `PasswordPolicyConfig` complexity rules (minimum length, ASCII-only, letter + digit requirement).
  - Retain strict minimum technical guardrails on every `MANUAL_PER_ROW` row password: must be non-empty after trimming whitespace, at most 128 Unicode characters (`chars().count() <= 128`), contain no Unicode control characters (`char::is_control`), and must not match the reserved value `reset` (case-insensitive after trimming).
  - Preserve existing operator-controlled `need_change_password` behavior (defaulting to off/`false` in `/admin/users/import?mode=generate` for `MANUAL_PER_ROW`, toggleable by the operator; if enabled, first-login password change via `PUT /api/users/me/password/first` continues enforcing the strong password policy).
  - Preserve all credential-handling invariants: Argon2id hashing with per-row salt, `generated_password = null`, zero plaintext echoing in responses/errors/logs/audit records, and rejecting batch `initial_password` combined with `MANUAL_PER_ROW`.
- **Surface backend 4xx error details in both account generator and Excel import**:
  - Fix `useUserImport` (`save()` chunk 4xx rejection, `save()` outer error rethrow, and `runPreflight()` error handling) to extract and display backend 4xx `serverMessage` (falling back to safe error-code messages, never leaking 5xx internal details) in both the PrimeVue top-center toast and the halted banner in `BulkUserPreview.vue`.
  - Update `UserGenerate.vue` helper copy for `MANUAL_PER_ROW` to clearly state the relaxed manual password rules and keep client-side `parseGeneratorLines` / `retryManualWithPasswords` aligned with the same non-echoing technical guardrails (trimmed non-empty, ≤128 characters, no control characters, non-`reset`).

### Out of Scope

- Relaxing password policy for `OWNER_DEFAULT`, `CUSTOM_UNIFORM` (including Excel import), `RANDOM_ALPHANUMERIC_10`, omitted legacy import mode, single-user creation (`POST /api/admin/users`), admin password reset (`PUT /api/admin/users/{id}`), self-registration (`POST /api/auth/register`), or self-service password change (`PUT /api/users/me/password`, `PUT /api/users/me/password/first`).
- Modifying database schema, OpenAPI DTO shapes, `POST /api/auth/login` authentication logic, or any unrelated admin pages.
- Unrelated in-flight workspace changes (`add-contest-realtime-alerts` / contest alert files).

## Capabilities

### New Capabilities

_(None)_

### Modified Capabilities

- `user-admin-management`: Update `MANUAL_PER_ROW` batch import validation from strong password policy to minimum technical guardrails (trimmed non-empty, ≤128 Unicode characters, no control characters, excluding case-insensitive trimmed `reset`), while keeping all other modes, endpoints, and credential-protection invariants unchanged.
- `classic-admin-users`: Update bulk user import and generator error handling so backend 4xx validation and conflict messages surface clearly in toast notifications and the halted preview banner (while keeping 5xx sanitized), and align `MANUAL_PER_ROW` generator guidance and client-side pre-checks with the relaxed manual password guardrails without exposing plaintext.

## Impact

- **Backend (delegated to `bot:GPT`)**:
  - `backend/crates/rhenium-user/src/admin/import.rs` (manual password validator and unit tests)
  - `backend/apps/rhenium-api/tests/part4_admin_users_and_online.rs` and `backend/crates/rhenium-user/tests/admin_bulk.rs` (update existing `MANUAL_PER_ROW` weak-password test expectations and add guardrail + weak-password login/first-change coverage)
- **Frontend (implemented directly by `Gemini`)**:
  - `frontend/src/features/admin/userImport.ts` (4xx `serverMessage` formatting across chunk failure, preflight failure, and outer catch; non-echoing `MANUAL_PER_ROW` guardrail checks)
  - `frontend/src/themes/classic/pages/admin/user/UserGenerate.vue` (updated `MANUAL_PER_ROW` helper copy)
  - `frontend/src/themes/classic/pages/admin/user/BulkUserPreview.vue` (accessible `role="alert"` on halted error reason)
  - `frontend/src/features/admin/userImport.test.ts`, `frontend/src/themes/classic/pages/admin/user/UserGenerate.test.ts`, and `frontend/src/themes/classic/pages/admin/user/UserImport.test.ts` (regression coverage)
- **Contracts & Database**: No schema migrations and no OpenAPI/DTO structural changes (`make verify-contracts` verifies zero unintended drift).
- **Security Posture**: Explicitly approved by Owner (Item 85 `e1648`) for authorized `user:create` operators in `MANUAL_PER_ROW` only; risk of weak manually chosen passwords is bounded to accounts explicitly provisioned by authorized administrators and mitigated by optional `need_change_password`, account expiration, IP strategies, and unchanged strong-password enforcement on all self-service/other admin flows.
