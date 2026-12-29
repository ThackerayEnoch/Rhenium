# Tasks

> **Governance Gate**: Implementation MUST NOT start until GPT6.3 returns `PLAN_APPROVED` AND the Owner explicitly reviews and approves this finalized Level 3 OpenSpec plan (proposal, design/risks, spec deltas, and verification plan).

## 1. Configuration, Request Transport, and Cookie Emission

- [x] 1.1 Implement `SessionCookieSecure` (`Always`, `Never`, `Auto`) in `rhenium-infra` and re-export in `rhenium-auth`. Test TOML booleans, TOML `"auto"`, `AUTH_SESSION_COOKIE_SECURE` env overrides and precedence, serialization, defaults (`false`), and invalid-value startup failures.
- [x] 1.2 Attach `RequestTransport` in `rhenium-api` `governance_middleware` and verify trusted (`https`, `http`, comma-separated, repeated headers, non-UTF-8/unrecognized fallback), untrusted (spoofed `X-Forwarded-Proto` ignored), and direct URI scheme behavior via in-process router tests.
- [x] 1.3 Apply transport-aware cookie builders (`build_session_cookie` / `build_clear_session_cookie`) to password login, legacy login, cookie renewal, logout, `change_password`, and `first_password`. Update `deploy/compose.prod.yml` (`${AUTH_SESSION_COOKIE_SECURE:-auto}`), `.env.prod.example` (with explicit notes on existing `.env.prod.local` `true` overrides, rollback scope, and same-host HTTPS->HTTP limitation), and `config/api.example.toml`.

## 2. Multi-Cookie Authentication, Bounded Best-Effort Logout, and OpenAPI Sync

- [x] 2.1 Collect up to 8 distinct non-empty `Authorization` cookie values in request order across all `Cookie` headers while preserving strict non-empty Bearer precedence (no fallback to Cookie). Admit the first valid session, carry the winning token into renewal, fail closed immediately on non-expired store errors, and assert a restricted first-password session ahead of a normal session rejects with `403 AUTH_FIRST_PASSWORD_REQUIRED` without renewing or switching identity.
- [x] 2.2 Implement unified `POST /api/auth/logout` semantics: non-empty Bearer revokes Bearer only; Cookie-only deduplicates up to `9` distinct values, rejects `> 8` with HTTP `400` (`ErrorCode::BadRequest`, zero revocations, no `Set-Cookie` clear header), and for `1..=8` performs best-effort revocation across ALL selected tokens in order—emitting root-path clear `Set-Cookie` only when all succeed, and returning the first store error without a clear header when any fails. Update `#[utoipa::path]` for `POST /api/auth/logout` (`400` response) and run `make sync-contracts`.
- [x] 2.3 Add comprehensive in-process tests covering: duplicate cookies collapsing below 8, 9 distinct cookies rejecting with `400` + zero revocations + no clear header, mid-list store failure still revoking remaining tokens + returning error without clear header + idempotent retry succeeding, strict Bearer precedence on logout even with `> 8` cookies, winning-token renewal, and an isolated RFC 6265bis §5.7 step-16 cookie-jar acceptance test covering clean HTTP login + follow-up request, trusted HTTPS login + follow-up request, and pre-existing same-host `Secure` cookie followed by HTTP login + recovery via HTTPS or clearing site cookies.

## 3. Verification

- [x] 3.1 From `backend/`, run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test -p rhenium-core -p rhenium-infra -p rhenium-auth -p rhenium-user -p rhenium-api`. Keep existing external-service tests ignored.
- [x] 3.2 Run `make verify-contracts`, `make openspec-check`, and `bash scripts/tests/nginx-proxy-entrypoint.sh` from the repository root.
- [x] 3.3 Render `deploy/compose.prod.yml` offline across 4 env matrices and verify `rhenium-api` alone receives the expected `AUTH_SESSION_COOKIE_SECURE` value (never `rhenium-judger`): (a) `.env.prod.example` -> `auto`, (b) `AUTH_SESSION_COOKIE_SECURE` unset (minimal required secrets only) -> `auto`, (c) explicit `true` -> `true`, and (d) explicit `false` -> `false`.
- [x] 3.4 Run `git diff --check`, `git diff --cached --exit-code`, and verify SHA-256 of the five excluded files against baseline hashes. Record full evidence, test counts, and coverage limits in `/tmp/rhenium-item66-backend/report.md`. Leave the Change active (unarchived) for independent code review.
