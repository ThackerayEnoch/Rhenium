# Design

## Context

See `proposal.md` for motivation and scope, and the delta specs under `specs/user-admin-management/spec.md` and `specs/classic-admin-users/spec.md` for normative behavior.

Two observed codebase issues drive this cross-layer Level 3 change:

1. **Backend (`backend/crates/rhenium-user/src/admin/import.rs`)**: `BatchPasswords::validate` currently validates every `InitialPasswordMode::ManualPerRow` row with `validate_password(value, policy)` (`reject_reserved_password` + `validate_strong_password_with_policy`), enforcing 8–64 printable ASCII characters with at least one letter and one digit. Meanwhile, `POST /api/auth/login` (`rhenium-user/src/auth/mod.rs`) verifies passwords via `verify_password` (Argon2id over full UTF-8 bytes) without complexity checks, and `PUT /api/users/me/password/first` (`rhenium-user/src/profile/password.rs`) already enforces `validate_strong_password_with_policy` whenever `need_change_password` is enabled.
2. **Frontend (`frontend/src/features/admin/userImport.ts`)**: `ApiError` (`frontend/src/api/errors.ts`) stores the generic HTTP/code fallback in `error.message` (which is `'请求失败，请稍后重试'` for HTTP 400 `VALIDATION_FAILED` and HTTP 409 `USER_ALREADY_EXISTS`) and stores the backend's 4xx response body `message` in `error.serverMessage`. In `useUserImport`:
   - Chunk 4xx rejection reads `chunkReason.message` instead of `chunkReason.serverMessage` / admin error mapping, producing `第 k/M 片导入失败（请求失败，请稍后重试），已停止后续分片。`.
   - `save()`'s outer `catch` reconstructs `new ApiError(reason.status, reason.code, reason.traceId, reason.message, reason.authHandled)`, overwriting `serverMessage` with generic `reason.message`.
   - `runPreflight()` reads `reason.message` instead of 4xx `serverMessage` / admin error mapping.

## Goals / Non-Goals

**Goals:**
- Relax password complexity validation strictly for `InitialPasswordMode::ManualPerRow` on `POST /api/admin/users/import`, retaining explicit minimum technical guardrails (trimmed non-empty, `<= 128` Unicode scalar values, no control characters, and rejecting case-insensitive trimmed `reset`).
- Keep backend authoritative for all manual password guardrails while adding matching non-echoing client-side pre-checks and clear helper copy in `/admin/users/import?mode=generate`.
- Surface backend 4xx `serverMessage` (with safe error-code fallbacks when `serverMessage` is absent) consistently across chunk import failures, submit-time preflight failures, and manual preflight failures on both `/admin/users/import?mode=generate` and `/admin/users/import`, while never leaking 5xx details.
- Maintain strict division of ownership: Rust backend changes & backend tests by `bot:GPT`, Vue/TypeScript frontend changes & frontend tests by `Gemini`, independent final audit by `bot:GPT6.3`.

**Non-Goals:**
- No change to `OWNER_DEFAULT`, `CUSTOM_UNIFORM`, `RANDOM_ALPHANUMERIC_10`, omitted legacy mode, single-user creation, password reset, registration, or self-service password change.
- No database migrations, no OpenAPI/DTO schema edits, and no edits to unrelated in-flight contest alert files on the working branch.

## Decisions

### Decision 1: Dedicated `validate_manual_password` guardrail in `rhenium-user/src/admin/import.rs`
- **Choice**: Add `const MAX_MANUAL_PASSWORD_CHARS: usize = 128;` and `fn validate_manual_password(value: &str) -> AppResult<()>` used exclusively by `InitialPasswordMode::ManualPerRow`.
  1. Missing or blank-only (`value.trim().is_empty()`): return `validation_error("手动初始密码缺失")`.
  2. Control characters (`value.chars().any(char::is_control)` — covers C0 `0x00..=0x1F`, DEL `0x7F`, and C1 `0x80..=0x9F`): return `validation_error("手动初始密码不能包含控制字符")`.
  3. Upper length bound (`value.chars().count() > MAX_MANUAL_PASSWORD_CHARS`, i.e., at most 512 UTF-8 bytes; Argon2id hashes full byte slices without 72-byte truncation): return `validation_error("手动初始密码长度不能超过 128 个字符")`.
  4. Reserved sentinel (`reject_reserved_password(value.trim())?`): rejects `"reset"` case-insensitively even when padded with spaces, returning `"密码不能使用保留值 reset"`.
- **Preservation of exact submitted string**: When valid, `for_row` hashes the exact submitted `value` (without trimming surrounding spaces if the operator intentionally included them around non-whitespace text) using Argon2id with a fresh random salt, matching how `POST /api/auth/login` verifies `request.password` verbatim.
- **Alternatives considered**:
  - *Removing all validation except `!value.is_empty()`*: Rejected because whitespace-only lines, embedded control characters (`\t`/`\0`/`\n`), arbitrary multi-megabyte inputs (Argon2id DoS), and legacy reserved `"reset"` carry operational and security risks. Owner explicitly selected the 4-part technical guardrail in Item 85 (`e1648`).
  - *Enforcing `PasswordPolicyConfig.max_len` (default 64) instead of 128*: Rejected to honor Owner's explicit 128-character bound and keep `MANUAL_PER_ROW` decoupled from `PasswordPolicyConfig`.

### Decision 2: Preserve operator-controlled `need_change_password` without restricted mode
- **Choice**: Keep `BatchPasswords::restricted()` returning `false` for `BatchPasswords::Manual` and keep existing `need_change_password` precedence (`item.need_change_password.or(request.need_change_password).unwrap_or(true)` in backend; default `false` in `/admin/users/import?mode=generate` UI).
- **Rationale**: Allows exam/lab administrators to issue simple passwords for direct login when desired, while still allowing them to toggle first-login password change on (which then enforces `validate_strong_password_with_policy` on `PUT /api/users/me/password/first`). Confirmed by Owner in Item 85 (`e1648`).

### Decision 3: Shared 4xx-aware error formatting in `frontend/src/features/admin/userImport.ts`
- **Choice**: Introduce an internal formatter in `useUserImport()` backed by `useAdminError()` so all three error paths share identical, sanitized semantics:
  - When `isAuthHandled(reason)` is true: return early / suppress duplicate toast or halt banner.
  - When `reason instanceof ApiError && reason.status === 401`: delegate to `useAdminError()` to invalidate session and redirect; because session invalidation synchronously clears the draft and advances `revision`, `isRunAlive()` / `isCheckAlive()` becomes `false` and suppresses stale UI updates.
  - When `reason instanceof ApiError && reason.status >= 400 && reason.status < 500`:
    1. Prefer `reason.serverMessage` (populated by `unwrap()` exclusively for 4xx responses when backend returns a non-empty `message`).
    2. Otherwise, if `reason.code === 'INITIAL_PASSWORD_MODE_UNAVAILABLE'`, return `'固定初始密码模式不可用，请选择其他方式。'`.
    3. Otherwise delegate to `useAdminError()` (code-specific fallback for `VALIDATION_FAILED`, `USER_ALREADY_EXISTS`, `PERM_FORBIDDEN`, etc., or `'操作未通过服务端校验。'` for 400).
  - For 5xx / 408 / network errors: never read `serverMessage` (chunk loop continues routing them to `haltUnknownChunk`, and preflight surfaces the sanitized generic message).
  - In `save()`'s outer `catch`: rethrow `reason` directly instead of recreating `ApiError` with `reason.message` as `serverMessage`.
  - In `BulkUserPreview.vue`: add `role="alert"` to the halted error message text displaying `runState.haltReason` so both toast and inline banner expose the concrete backend error accessibly.
- **Alternatives considered**:
  - *Changing `ApiError.message` globally in `frontend/src/api/errors.ts`*: Rejected because other views and tests rely on `ApiError.message` remaining the generic status/code message and explicitly opt into `serverMessage` via `apiErrorMessage` or `useAdminError`. Scoped fix in `userImport.ts` avoids unintended blast radius.

### Decision 4: Matching non-echoing frontend pre-checks for `MANUAL_PER_ROW`
- **Choice**: Export `validateManualPassword(password: string): string | null` from `frontend/src/features/admin/userImport.ts` and invoke it in both `parseGeneratorLines` (initial paste load) and `retryManualWithPasswords` (halted manual retry):
  - Rejects blank/whitespace-only, control characters (`code <= 0x1f || (code >= 0x7f && code <= 0x9f)`, identical to Rust `char::is_control`), `Array.from(password).length > 128` (Unicode code point count, identical to Rust `chars().count()`), and `password.trim().toLowerCase() === 'reset'`.
  - Error messages reference only the 1-based line number and reason — never the submitted password text.
  - Because `parseGeneratorLines` throws before `UserGenerate.vue` calls `clearPasswordInput()`, operators can fix a typo immediately; backend remains authoritative for direct API callers.

## Risks / Trade-offs

- **[Risk] Weak passwords created under `MANUAL_PER_ROW` could be targeted by online guessing** → Mitigation: Restricted strictly to authenticated, unrestricted sessions with `user:create`; existing `LoginGuard` IP rate limiting, per-account failure lockout, `login_log` auditing, optional account `expire_at`, IP allowlists, and optional `need_change_password` remain fully active. All self-service and other admin password flows keep strong password enforcement.
- **[Risk] Existing backend integration test `part4_admin_users_and_online.rs` expects `"weak"` to be rejected in `MANUAL_PER_ROW`** → Mitigation: Update `verify_manual_import` to replace `"weak"` rejection with guardrail rejections (control chars, 129 chars, `"reset"`, `" reset "`) and explicitly test that weak manual passwords (e.g., `"weak"`, `"123456"`, `"密码 123"`) are accepted, stored as Argon2id hashes, authenticate cleanly, and still require strong passwords on `first_password` when `need_change_password = true`.
- **[Risk] Parallel in-flight work on `master` (Item 84 `add-contest-realtime-alerts`)** → Mitigation: File scopes are strictly disjoint (`backend/crates/rhenium-user/` + `backend/apps/rhenium-api/tests/` + `frontend/src/features/admin/userImport*` + `frontend/src/themes/classic/pages/admin/user/{UserGenerate,BulkUserPreview,UserImport}*`). Preserve all unrelated dirty files without touching them, and run backend implementation via an isolated child worktree if Item 84 is still uncommitted when implementation begins, or directly on the target worktree with strict file-whitelist enforcement.
- **[Risk] Credential leakage via error messages or retry inputs** → Mitigation: Neither backend `validation_error` nor frontend `validateManualPassword` ever interpolates password content; tests explicitly assert `assert_no_credentials` on backend responses and check DOM/toast absence on frontend.

## Migration Plan

- No database migration or contract regeneration required.
- Rollback is a clean revert of the scoped `rhenium-user` validation helper/tests and `frontend` admin import files; accounts already created with Argon2id hashes continue authenticating normally after rollback.
