# Tasks: Production Reverse Proxy Real-IP Restoration and WebVPN Rate-Limit Exemption

## G0.0 Implementation Approval Gate (Required Before T1)

- [x] **G0.0** Complete `GPT6.3` independent plan review (`PLAN_APPROVED` with zero open P0/P1), then present the finalized OpenSpec manifest hash, security/rollout risks (including Host Nginx Mode 1 vs Mode 2, fail-closed exemption gate, and offline Nginx runtime blocker rule), verification plan, and §6 cutover/rollback runbook to the Owner for explicit implementation approval (or cite an explicit Owner approval covering that exact approved snapshot). Keep implementation authorization, dual acceptance (`Gemini` + `GPT6.3`), and `git push`/release authorization strictly separate.

## T1. Backend Configuration, LoginGuard Exemption & End-to-End Handler Verification

- [x] **T1.1** Update `backend/crates/rhenium-infra/src/config.rs` and `config/api.example.toml`:
  - Add `ExemptIpCidr` canonical IPv4/IPv6/CIDR parser and matcher matching design §2 strictly (rejecting `/0`, non-zero host bits, leading zeros, dotted-quad IPv6 tail such as `::ffff:172.16.226.97` or `2001:db8::192.0.2.1`, `::ffff:0:0/96` in hex form, empty segments, and malformed tokens; canonicalizing incoming `::ffff:a.b.c.d` via `to_canonical()` in `contains`).
  - Add `ip_exempt_list: Vec<String>` to `LoginGuardConfig` (dropping `Copy` on `LoginGuardConfig` and `AuthConfig`), wire `[auth.login_guard]` TOML and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` env override (`env > TOML > empty default`, with explicit empty/blank env clearing TOML to empty).
  - Validate `ip_exempt_list` inside `LoginGuardConfig::validate()` and document `ip_exempt_list = []` in `config/api.example.toml`.
  - Add unit tests in `backend/crates/rhenium-infra/src/config_tests.rs` asserting the **shared canonical CIDR parity vector** (identical to T2.3), TOML/env precedence (unset, set, explicit empty clearing TOML), deduplication, and `JudgerConfig` rejection of `[auth]`.
- [x] **T1.2** Update `backend/crates/rhenium-auth/src/login_guard.rs` and add backend integration/HTTP verification:
  - Pre-parse `exempt_cidrs` in `with_config`, `in_memory`, and `in_memory_at`.
  - Short-circuit `check_ip_rate_limit` to `Ok(())` without mutating Redis/InMemory counters when the normalized IP parses as an `IpAddr` matching `exempt_cidrs` (including IPv4-mapped IPv6 `::ffff:172.16.226.97` against `172.16.226.97`).
  - Preserve blank/whitespace rejection, non-IP sentinel handling (`"unknown"`), and per-account failure lockouts (`ensure_account_not_locked` / `record_login_failure`).
  - Add unit tests in `backend/crates/rhenium-auth/src/login_guard.rs` covering exact IP, CIDR, IPv4-mapped IPv6, non-exempt throttling, exempt IP preserving account lockout, blank rejection, and `"unknown"` sentinel.
  - Add/run isolated handler tests (against an isolated disposable temporary PostgreSQL instance initialized from `db/DB_init.sql` or isolated test fixture — NEVER touching host PostgreSQL `127.0.0.1:5432`) verifying BOTH endpoints under an exempt IPv4 `client_ip = 172.16.226.97`:
    - `POST /api/auth/login`: repeated requests (> `ip_rate_limit`) bypass IP rate limiting, valid login succeeds and logs `login_log.ip = "172.16.226.97"`, consecutive wrong passwords still trigger `AuthAccountLocked` and log `"172.16.226.97"`, and restrictive `user_ip_strategy` still rejects with `AuthIpBlocked` (403) while logging `"172.16.226.97"`.
    - `POST /api/auth/login/legacy` (empty JSON `{}`): repeated requests (> `ip_rate_limit`) bypass IP rate limiting, valid synthetic legacy session succeeds and logs `"172.16.226.97"`, pre-locking the same normalized account via normal login failures or isolated `LoginGuard::record_login_failure` causes `login_legacy` to reject with `AuthAccountLocked` (without adding password-failure semantics to `login_legacy`), and restrictive `user_ip_strategy` still rejects with `AuthIpBlocked` (403) while logging `"172.16.226.97"`.
  - Add/verify `backend/apps/rhenium-api/src/http_tests.rs` asserting `RequestContext.client_ip` honors container Nginx's `X-Real-IP` over spoofed leftmost `X-Forwarded-For` when `TRUST_PROXY_HEADERS=true`.
- [x] **T1.3** Run backend static & test gates:
  - `cargo fmt --manifest-path backend/Cargo.toml --check`
  - `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra -p rhenium-auth`
  - Targeted `rhenium-api` (`http_tests`) and isolated `rhenium-user` login/legacy/audit/ip_strategy tests
  - `cargo check --manifest-path backend/Cargo.toml --workspace --all-targets`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings`

## T2. Production Nginx Entrypoint, Compose, Env Templates & Isolated Runtime Verification

- [x] **T2.1** Add `deploy/nginx/15-rhenium-proxy.sh` (POSIX `#!/bin/sh`, `0755`) and update `deploy/nginx/prod.conf` and `deploy/docker/Dockerfile.web`:
  - Implement strict POSIX `sh` + `awk` validation matching design §2 identically (pure colon-hex IPv6, no dotted-quad IPv6, zero host bits, `/0` rejected, `::ffff:0:0/96` rejected, empty segments rejected, header allowlist `X-Forwarded-For` | `X-Real-IP`).
  - Atomically render `/etc/nginx/conf.d/rhenium-proxy.inc` (overrideable via `RHENIUM_NGINX_PROXY_INC`) with `set_real_ip_from` / `real_ip_header` / `real_ip_recursive on` (when trusted proxies are non-empty), `geo $realip_remote_addr $rhenium_from_trusted_proxy`, and `geo $rhenium_rate_limit_exempt`.
  - Update `deploy/nginx/prod.conf` to include `rhenium-proxy.inc`, key `api_limit` and `auth_limit` on `$rhenium_limit_key`, preserve normalized `X-Forwarded-Proto` only when `$rhenium_from_trusted_proxy` is `1`, and set `proxy_read_timeout 180s;` / `proxy_send_timeout 180s;` on API locations.
  - Update `deploy/docker/Dockerfile.web` to install `15-rhenium-proxy.sh` into `/docker-entrypoint.d/15-rhenium-proxy.sh` (`chmod +x`) and seed default `rhenium-proxy.inc` at build time.
- [x] **T2.2** Update `deploy/compose.prod.yml`, `deploy/compose.dev.yml`, `.env.prod.example`, `.env.example`, and `.env.dev.example`:
  - Keep `rabbitmq` in `compose.prod.yml` without a data volume.
  - Bind `nginx` in `compose.prod.yml` to `"${NGINX_HOST_BIND:-127.0.0.1}:${NGINX_HOST_PORT:-8080}:80"`, pass `NGINX_TRUSTED_PROXIES`, `NGINX_REAL_IP_HEADER`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, and add `/health` `healthcheck`.
  - Pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST: ${AUTH_LOGIN_GUARD_IP_EXEMPT_LIST:-}` to exact receive sets: `{nginx, rhenium-api}` in `compose.prod.yml`, and `{rhenium-api}` in `compose.dev.yml` (strictly excluded from `rhenium-judger` and all other services).
  - Write approved defaults into `.env.prod.example` (`NGINX_HOST_BIND=127.0.0.1`, `NGINX_HOST_PORT=8080`, candidate `NGINX_TRUSTED_PROXIES=127.0.0.1,172.17.0.0/16,172.18.0.0/15,172.20.0.0/14,172.24.0.0/13` with Mode 1 / Mode 2 narrowing comments, `NGINX_REAL_IP_HEADER=X-Forwarded-For`, `CORS_ALLOWED_ORIGINS=https://acm.ujn.edu.cn`, `AUTH_SESSION_COOKIE_SECURE=true`, `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`) and add commented placeholders to `.env.example` and `.env.dev.example`.
- [x] **T2.3** Add `scripts/tests/nginx-proxy-entrypoint.sh` and run full verification gates:
  - Script & parity gate: `sh -n deploy/nginx/15-rhenium-proxy.sh && sh scripts/tests/nginx-proxy-entrypoint.sh` asserting the exact same valid/invalid IPv4/IPv6/CIDR matrix as T1.1, atomic write on failure, and directive injection rejection.
  - Isolated live Nginx runtime gate: execute real `15-rhenium-proxy.sh` + `prod.conf` inside an ephemeral `nginx:1.27-alpine` container against a synthetic echo upstream covering normal IP, WebVPN `172.16.226.97`, untrusted direct peer spoofing, trusted-proxy spoofing (`172.16.226.97, 8.8.8.8` and `10.2.3.4, 172.16.226.97`), empty lists, both allowed `NGINX_REAL_IP_HEADER` values, `X-Forwarded-Proto` preservation/fallback, and live `auth_limit` / `api_limit` burst assertions. If `nginx:1.27-alpine` is unavailable offline, record the runtime gate explicitly as **UNVERIFIED (pre-deployment blocker)** and do NOT claim proxy-chain runtime pass.
  - Offline Compose rendering matrix using explicit `docker compose --env-file <env> -f deploy/compose.prod.yml config` (without echoing secrets in reports):
    1. `compose.prod.yml` with `.env.prod.example` (positive & negative service assertions);
    2. `compose.prod.yml` three-state runbook render via temporary synthetic env files (containing ONLY synthetic placeholders for the 4 `:?` required secrets `POSTGRES_PASSWORD`, `RABBITMQ_DEFAULT_PASS`, `GO_JUDGE_TOKEN`, `JUDGER_INTERNAL_TOKEN` plus the state toggles): (a) initial cutover empty-exemption state (`AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=` unset/empty, `127.0.0.1:8080:80`, verifying explicit empty-string injection on `{nginx, rhenium-api}` and `X-Forwarded-For` default), (b) enabled WebVPN state (`AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`, `127.0.0.1:8080:80`), and (c) emergency revocation state (reverted to `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=`, `127.0.0.1:8080:80`, never `0.0.0.0:80:80`);
    3. `compose.dev.yml` with `.env.dev.example` and `.env.example` (verifying `{rhenium-api}` exact receive set and `rhenium-judger` exclusion).
  - `make openspec-check`
  - `git diff --check` (preserving Owner's unrelated `README.md` untouched).

## T3. Dual Acceptance, Local Commit & Archive

- [x] **T3.1** Dual acceptance by `Gemini` and `GPT6.3` (`FINAL_APPROVED`) on the frozen implementation manifest.
- [x] **T3.2** Local `git commit` (staging only authorized files, never `README.md`) and OpenSpec archive; wait for explicit Owner release authorization before `git push`.

## Known Boundaries & Rollout Blockers

- Host Nginx configuration on the target server (Mode 1 or Mode 2 per design §1.2) and live verification against the university upstream proxy and WebVPN `172.16.226.97` remain target-host rollout gates; `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` MUST stay empty in production until design §1.2's 4-point pre-enablement gate passes.
- Never connect to or write to any host PostgreSQL database (`127.0.0.1:5432`).
