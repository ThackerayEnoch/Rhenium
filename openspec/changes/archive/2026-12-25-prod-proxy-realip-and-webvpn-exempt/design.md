# Design: Production Reverse Proxy Real-IP Restoration and WebVPN Rate-Limit Exemption

## 1. End-to-End Proxy Topology, Integration Modes & Anti-Spoofing Invariants

Production traffic traverses four hops:

`Client / WebVPN (172.16.226.97) -> University Upstream HTTPS Proxy -> Host Nginx -> Container Nginx (127.0.0.1:8080 -> :80) -> rhenium-api (:8080)`

### 1.1 Template Default vs Field Narrowing (`172.16.226.97` Exclusion)

Docker's default bridge and Compose networks allocate from `172.17.0.0`–`172.31.255.255`, whereas the university WebVPN server `172.16.226.97` lies inside `172.16.0.0/16`.

- `.env.prod.example` retains the Owner-approved candidate template default:
  `NGINX_TRUSTED_PROXIES=127.0.0.1,172.17.0.0/16,172.18.0.0/15,172.20.0.0/14,172.24.0.0/13`
- This default is a **candidate Docker bridge range**, NOT a field-verified fact for every host. During production rollout, the operator MUST inspect the actual peer address arriving at container Nginx (`docker network inspect <prod_backend_net>`) and narrow `NGINX_TRUSTED_PROXIES` in `.env.prod.local` to the exact verified bridge gateway / subnet (plus exact university upstream proxy IP if using Mode 2 below).
- **Hard prohibition**: NEVER place `172.16.0.0/12`, `172.16.0.0/16`, or `172.16.226.97` into `NGINX_TRUSTED_PROXIES`.

### 1.2 Host Nginx Integration Checklist (Choose Exactly One Mode Before Rollout)

Container Nginx MUST NOT assume the university upstream proxy IP is already trusted. Operators MUST explicitly choose and verify **one** of the following two modes on the target server:

#### Mode 1 (Preferred — Host-Restored Single-Hop)
- **Host Nginx responsibilities**:
  1. Trust ONLY the field-verified exact university upstream proxy IP/CIDR: `set_real_ip_from <school_upstream_ip>; real_ip_header X-Forwarded-For; real_ip_recursive on;`.
  2. **Overwrite** (do NOT append) outbound client-IP and protocol headers to `http://127.0.0.1:8080`:
     - `proxy_set_header Host $host;`
     - `proxy_set_header X-Real-IP $remote_addr;`
     - `proxy_set_header X-Forwarded-For $remote_addr;` (single verified IP, no stale upstream chain)
     - `proxy_set_header X-Forwarded-Proto https;` (or normalized `$http_x_forwarded_proto` restricted to the verified school upstream peer)
  3. Set `client_max_body_size 128m;`, `proxy_read_timeout 180s;`, `proxy_send_timeout 180s;`, and WebSocket `Upgrade`/`Connection`.
- **Container Nginx `.env.prod.local` settings**:
  - `NGINX_TRUSTED_PROXIES=<actual_docker_bridge_gateway_ip_or_narrow_subnet>` (plus `127.0.0.1` if applicable; verified disjoint from `172.16.226.97`).
  - `NGINX_REAL_IP_HEADER=X-Real-IP` (or `X-Forwarded-For`, since Host Nginx emits a single overwritten verified IP).

#### Mode 2 (Pass-Through Chain)
- **Host Nginx responsibilities**:
  1. Forward `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;` and `proxy_set_header X-Forwarded-Proto <verified_https_or_upstream_proto>;` (plus `Host`, `128m`, `180s`, WebSocket headers).
  2. Verify the exact append behavior of BOTH hops (school upstream proxy appends direct client/WebVPN IP; Host Nginx appends school upstream IP).
- **Container Nginx `.env.prod.local` settings**:
  - `NGINX_TRUSTED_PROXIES=<actual_docker_bridge_gateway_ip>,<verified_school_upstream_exact_ip_or_cidr>` (strictly disjoint from `172.16.226.97`, never `172.16.0.0/16` or `172.16.0.0/12`).
  - `NGINX_REAL_IP_HEADER=X-Forwarded-For` (`real_ip_recursive on`).
- **Failure mode avoided**: If Host Nginx appends `<school_upstream_ip>` and `<school_upstream_ip>` is missing from `NGINX_TRUSTED_PROXIES`, container Nginx stops at `<school_upstream_ip>` and misidentifies BOTH normal users and WebVPN users as `<school_upstream_ip>`, breaking rate limits, audit logs, and exam `user_ip_strategy`.

#### Fail-Closed Pre-Enablement Gate (Applies to Both Modes)
`AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` MUST remain **empty** on production until all 4 preconditions are verified on the target host:
1. Selected mode (Mode 1 or Mode 2) is configured and proxy headers arrive as specified;
2. Every IP/CIDR in `NGINX_TRUSTED_PROXIES` is field-confirmed, narrowed to actual hops, and disjoint from `172.16.226.97`;
3. A normal direct/campus request produces the user's real IP in both Nginx logs / `X-Real-IP` and `rhenium-api` `login_log.ip`, and is evaluated against that real IP in `user_ip_strategy`;
4. A WebVPN request produces `172.16.226.97` in both Nginx and `rhenium-api` `login_log.ip`, and is evaluated against `172.16.226.97` in `user_ip_strategy`.
If proxy headers are missing, trusted hops are unconfirmed, or the observed chain diverges from the selected mode, **do NOT enable WebVPN exemption**.

### 1.3 Four-Case Anti-Spoofing Matrix (Given Valid Mode 1 or Mode 2 Setup)

Container Nginx evaluates `set_real_ip_from` / `real_ip_header` / `real_ip_recursive on` in `http` context (`NGX_HTTP_POST_READ_PHASE`), rewriting `$remote_addr` and `$binary_remote_addr` before `limit_req` (`NGX_HTTP_PREACCESS_PHASE`) and before `proxy_set_header X-Real-IP $remote_addr;`. `rhenium-api` (`backend/apps/rhenium-api/src/http.rs`) reads `X-Real-IP` first.

| Scenario | Arriving Header at Container Nginx (Mode 2 example) | Post-`realip` `$remote_addr` | Nginx `limit_req` | `rhenium-api` `client_ip` & `login_log.ip` | `LoginGuard` IP Limit | Account Lockout & `user_ip_strategy` |
|---|---|---|---|---|---|---|
| Direct campus/public client (`202.x.x.x`) | `202.x.x.x, <verified_upstream>` | `202.x.x.x` | Enforced (`$binary_remote_addr`) | `202.x.x.x` | Enforced | Enforced (`202.x.x.x`) |
| WebVPN user (`172.16.226.97`, no real IP) | `172.16.226.97, <verified_upstream>` | `172.16.226.97` | Exempt (`""`) | `172.16.226.97` | Exempt | **Enforced (`172.16.226.97`)** |
| External attacker (`8.8.8.8`) spoofing `XFF: 172.16.226.97` | `172.16.226.97, 8.8.8.8, <verified_upstream>` | `8.8.8.8` (stops at untrusted `8.8.8.8`) | Enforced (`8.8.8.8`) | `8.8.8.8` | Enforced | Enforced (`8.8.8.8`) |
| Attacker behind WebVPN spoofing `XFF: 10.2.3.4` | `10.2.3.4, 172.16.226.97, <verified_upstream>` | `172.16.226.97` (WebVPN NOT trusted) | Exempt (`172.16.226.97`) | `172.16.226.97` | Exempt | **Enforced (`172.16.226.97`, lab IP `10.2.3.4` never trusted)** |

---

## 2. Shared Canonical IP / CIDR Grammar (Zero Divergence Between Rust & BusyBox `awk`)

Both Rust (`rhenium-infra::config`) and the Nginx entrypoint script (`deploy/nginx/15-rhenium-proxy.sh`) MUST implement the **exact same** grammar and pass a **shared canonical test vector matrix**:

1. **Empty input**: Unset or ASCII-whitespace-only string resolves to an empty list `[]`.
2. **Env list splitting**: Split on `,`, trim ASCII whitespace around each item. When the input is non-blank, any empty item (e.g., `,172.16.226.97`, `172.16.226.97,`, `a,,b`) MUST fail fast.
3. **TOML array items**: Trim ASCII whitespace on each string element; any empty string element MUST fail fast.
4. **Canonical IPv4 / IPv6 / CIDR rules**:
   - **Bare IPv4**: 4 decimal octets `0..=255` with no leading zeros (e.g., `01` rejected), normalized to `/32`.
   - **IPv4 CIDR**: `addr/prefix` with `1 <= prefix <= 32` (no leading zeros on octets or prefix; `/0` rejected) and strictly zero host bits (`ip_u32 & !mask == 0`).
   - **Bare IPv6**: Pure colon-hex IPv6 syntax (`0-9a-fA-F`, 1–4 hex digits per group, at most one `::`, expanding to exactly 8 × 16-bit segments; **embedded dotted-quad IPv4-in-IPv6 notation such as `::ffff:172.16.226.97` or `2001:db8::192.0.2.1` is strictly rejected in BOTH Rust and `awk`** so the two parsers never diverge), excluding `::ffff:0:0/96` (including pure hex form such as `::ffff:ac10:e261`), normalized to `/128`.
   - **IPv6 CIDR**: Pure colon-hex `addr/prefix` with `1 <= prefix <= 128` (no leading zeros on prefix; `/0` rejected), strictly zero host bits (`ip_u128 & !mask == 0`), and network outside `::ffff:0:0/96` (`segments[0..5] == [0,0,0,0,0] && segments[5] == 0xffff` rejected).
   - **Character safety**: Reject any embedded whitespace, control characters, quotes, semicolons, braces, or non-IP/CIDR tokens.
5. **Deduplication**: Canonicalized duplicates are deduplicated preserving first-seen order.

---

## 3. Backend Changes (`rhenium-infra` & `rhenium-auth`)

### 3.1 `rhenium-infra::config` (`backend/crates/rhenium-infra/src/config.rs`)

- Define `pub struct ExemptIpCidr` with:
  - `ExemptIpCidr::parse_canonical(raw: &str) -> AppResult<Self>` implementing §2 strictly (explicitly rejecting dotted-quad IPv6 tail such as `2001:db8::192.0.2.1` or `::ffff:172.16.226.97` before or alongside `IpAddr` parsing);
  - `ExemptIpCidr::contains(&self, ip: IpAddr) -> bool` canonicalizing incoming `ip` via `IpAddr::V6(v6) => v6.to_canonical()` before bitmask matching (so incoming `::ffff:172.16.226.97` matches configured `172.16.226.97/32` or `172.16.226.0/24`);
  - `Display` formatting as `{address}/{prefix}`.
- Update `LoginGuardConfig`:
  - Drop `Copy` on `LoginGuardConfig` and `AuthConfig` (keep `Clone, Debug, PartialEq, Eq, Serialize, Deserialize`; `SessionConfig` and `PasswordPolicyConfig` remain `Copy`).
  - Add `pub ip_exempt_list: Vec<String>` (default `Vec::new()`).
  - Add `pub fn parsed_ip_exempt_cidrs(&self) -> AppResult<Vec<ExemptIpCidr>>` and invoke it in `LoginGuardConfig::validate()`.
- Update `LoginGuardFileConfig` with `ip_exempt_list: Option<Vec<String>>` and document `ip_exempt_list = []` in `config/api.example.toml`.
- Environment precedence in `ApiConfig::from_toml_and_lookup`:
  - Read `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`.
  - When `Some(raw)` is present: parse via §2 (an explicit empty/blank string `""` overrides TOML to `Vec::new()`, consistent with `CORS_ALLOWED_ORIGINS`; note that Compose `${AUTH_LOGIN_GUARD_IP_EXEMPT_LIST:-}` injects explicit `""` when unset in `.env`, which clears TOML rather than falling back to TOML).
  - When `None`: use `file.auth.login_guard.ip_exempt_list.unwrap_or_default()`.
- `JudgerConfig` continues rejecting `[auth]` in TOML and never reads `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`.

### 3.2 `rhenium-auth::login_guard` (`backend/crates/rhenium-auth/src/login_guard.rs`)

- Store `exempt_cidrs: Vec<ExemptIpCidr>` on `LoginGuard`, initialized from `config.parsed_ip_exempt_cidrs()?` in `with_config`, `in_memory`, and `in_memory_at` (empty in `new` / `in_memory_default`).
- In `LoginGuard::check_ip_rate_limit(&self, ip: &str)`:
  1. Call `let ip = normalize_ip(ip)?;` first (rejecting empty/whitespace strings).
  2. If `ip.parse::<IpAddr>().ok().is_some_and(|addr| self.exempt_cidrs.iter().any(|cidr| cidr.contains(addr)))`, return `Ok(())` immediately without touching Redis or in-memory IP counters.
  3. Non-IP sentinels (e.g., `"unknown"` from `legacy_hustoj` when `client_ip` is `None`) do not match any exempt CIDR and remain subject to normal rate-limit counting.
- **Preserved security boundaries**:
  - `ensure_account_not_locked`, `record_login_failure`, and `clear_login_failures` are untouched and still lock accounts on consecutive failures from exempt IPs (`POST /api/auth/login` records password failures and locks; `POST /api/auth/login/legacy` accepts empty JSON `{}` without a password and still enforces `ensure_account_not_locked` against any existing lock for that normalized account).
  - `rhenium-user`'s `login_log` continues recording `RequestContext.client_ip.to_string()` verbatim (so IPv4 WebVPN requests record `"172.16.226.97"` on both success and rejection; IPv4-mapped IPv6 canonicalization applies only to `LoginGuard` exemption matching and `ip_policy` matching, without altering `login_log` formatting).
  - `rhenium-user`'s `ip_policy::evaluate_ip_login_policy` (`user_ip_strategy` / `user_ip_whitelist`) is untouched and still rejects `172.16.226.97` whenever the user's active IP policy does not permit it.

---

## 4. Container Nginx, Entrypoint, Compose & Env Templates

### 4.1 Entrypoint Generator (`deploy/nginx/15-rhenium-proxy.sh`)

- Pure POSIX `#!/bin/sh` (`set -eu`, mode `0755`), compatible with Alpine BusyBox `sh`/`awk` and Linux `sh`/`awk`.
- Output path defaults to `/etc/nginx/conf.d/rhenium-proxy.inc` (overrideable via `RHENIUM_NGINX_PROXY_INC` for isolated tests).
- Validates fail-fast before touching the output file:
  - `NGINX_TRUSTED_PROXIES` (default empty) using §2 grammar (pure colon-hex IPv6, no dotted-quad IPv6, zero host bits, `/0` rejected);
  - `NGINX_REAL_IP_HEADER` (default `X-Forwarded-For` when unset or empty) strictly matching `X-Forwarded-For` or `X-Real-IP`;
  - `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` (default empty) using §2 grammar.
- Writes atomically (temp file in target directory + `mv`):
  - When `NGINX_TRUSTED_PROXIES` is non-empty: emits `set_real_ip_from <cidr>;`, `real_ip_header <header>;`, and `real_ip_recursive on;`.
  - Always emits `geo $realip_remote_addr $rhenium_from_trusted_proxy { default 0; <trusted entries... 1;> }`.
  - Always emits `geo $rhenium_rate_limit_exempt { default 0; <exempt entries... 1;> }`.

### 4.2 Production Nginx Config (`deploy/nginx/prod.conf`) & `Dockerfile.web`

- `deploy/nginx/prod.conf`:
  - Include `/etc/nginx/conf.d/rhenium-proxy.inc;` in `http` context before `map` and `limit_req_zone`.
  - Map exempt flag to empty rate-limit key (`""` disables `limit_req` for that request):
    ```nginx
    map $rhenium_rate_limit_exempt $rhenium_limit_key {
        1       "";
        default $binary_remote_addr;
    }
    ```
  - Normalize `X-Forwarded-Proto` and honor it ONLY when `$rhenium_from_trusted_proxy` is `1`:
    ```nginx
    map $http_x_forwarded_proto $rhenium_normalized_proto {
        "~*^https(?:\s*,.*)?$" https;
        "~*^http(?:\s*,.*)?$"  http;
        default                "";
    }

    map "$rhenium_from_trusted_proxy:$rhenium_normalized_proto" $rhenium_forwarded_proto {
        "1:https" https;
        "1:http"  http;
        default   $scheme;
    }
    ```
  - Key both `api_limit` (`30r/s`) and `auth_limit` (`5r/s`) on `$rhenium_limit_key`.
  - On both `/api/auth/(login|register)` and `/api/` locations, set `proxy_set_header X-Forwarded-Proto $rhenium_forwarded_proto;`, `proxy_read_timeout 180s;`, and `proxy_send_timeout 180s;`.
- `deploy/docker/Dockerfile.web`:
  - Copy `deploy/nginx/15-rhenium-proxy.sh` to `/docker-entrypoint.d/15-rhenium-proxy.sh`, `chmod +x`, and invoke it once with empty defaults during image build to seed a valid `/etc/nginx/conf.d/rhenium-proxy.inc` (never run `nginx -t` inside `Dockerfile.web` because upstream `rhenium-api` DNS does not exist at build time).

### 4.3 Compose Exact Service Receive Sets & Environment Templates

- **Exact `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` receive sets**:
  - `deploy/compose.prod.yml`: **exactly `{nginx, rhenium-api}`** (strictly absent from `rhenium-judger`, `go-judge`, `postgres`, `redis`, `rabbitmq`).
  - `deploy/compose.dev.yml`: **exactly `{rhenium-api}`** (strictly absent from `rhenium-judger`, `go-judge`, `frontend`, `nginx`, `postgres`, `redis`, `rabbitmq`).
- `deploy/compose.prod.yml`:
  - `rabbitmq`: unchanged (no `/var/lib/rabbitmq` volume).
  - `nginx`:
    - `ports: ["${NGINX_HOST_BIND:-127.0.0.1}:${NGINX_HOST_PORT:-8080}:80"]`
    - `environment`: `NGINX_TRUSTED_PROXIES: ${NGINX_TRUSTED_PROXIES:-}`, `NGINX_REAL_IP_HEADER: ${NGINX_REAL_IP_HEADER:-X-Forwarded-For}`, `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST: ${AUTH_LOGIN_GUARD_IP_EXEMPT_LIST:-}`
    - `healthcheck`: `["CMD-SHELL", "wget -qO- http://127.0.0.1/health >/dev/null || exit 1"]` (`interval: 10s`, `timeout: 3s`, `retries: 5`, `start_period: 5s`).
- `.env.prod.example`:
  - Write Owner-approved defaults (`NGINX_HOST_BIND=127.0.0.1`, `NGINX_HOST_PORT=8080`, `NGINX_TRUSTED_PROXIES=127.0.0.1,172.17.0.0/16,172.18.0.0/15,172.20.0.0/14,172.24.0.0/13`, `NGINX_REAL_IP_HEADER=X-Forwarded-For`, `CORS_ALLOWED_ORIGINS=https://acm.ujn.edu.cn`, `AUTH_SESSION_COOKIE_SECURE=true`, `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`) with explicit comments on narrowing `NGINX_TRUSTED_PROXIES` at rollout and excluding `172.16.0.0/16` / `172.16.226.97`, plus noting that Compose injects explicit `""` when unset.
- `.env.example` & `.env.dev.example`: add commented `# AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=` documentation.

---

## 5. Verification Strategy & Release-Blocking Rules

1. **Shared CIDR parity & backend unit/handler verification** (no host DB touched):
   - `config_tests.rs` and `scripts/tests/nginx-proxy-entrypoint.sh` assert the exact same valid & invalid IPv4/IPv6/CIDR matrix.
   - `login_guard.rs` unit tests cover exact IP, CIDR, IPv4-mapped IPv6 (`::ffff:172.16.226.97` matching `172.16.226.97`), non-exempt throttling, exempt IP preserving account lockout, blank rejection, and `"unknown"` sentinel.
   - Isolated handler tests (using disposable `initdb` temporary PostgreSQL or isolated test fixture — NEVER connecting to host `127.0.0.1:5432`) verify BOTH endpoints under an exempt IPv4 `client_ip = 172.16.226.97`:
     - `POST /api/auth/login`: repeated requests (> `ip_rate_limit`) do NOT return `RateLimitExceeded`, valid login succeeds and logs `login_log.ip = "172.16.226.97"`, consecutive wrong passwords still trigger `AuthAccountLocked` at `max_fail_attempts` and log `"172.16.226.97"`, and a restrictive `user_ip_strategy` still rejects with `AuthIpBlocked` (403) while logging `"172.16.226.97"`.
     - `POST /api/auth/login/legacy` (empty JSON `{}`, no password field): repeated requests (> `ip_rate_limit`) do NOT return `RateLimitExceeded`, valid synthetic legacy session succeeds and logs `"172.16.226.97"`, pre-locking the same normalized account via normal login failures or isolated `LoginGuard::record_login_failure` causes `login_legacy` to reject with `AuthAccountLocked` (without adding password-failure semantics to `login_legacy`), and a restrictive `user_ip_strategy` still rejects with `AuthIpBlocked` (403) while logging `"172.16.226.97"`.
   - `rhenium-api` `http_tests.rs` verifies `RequestContext.client_ip` honors container Nginx's `X-Real-IP` over spoofed leftmost `X-Forwarded-For` when `TRUST_PROXY_HEADERS=true`.
2. **Isolated live Nginx proxy runtime verification**:
   - Run an ephemeral `nginx:1.27-alpine` container + local synthetic echo upstream (reflecting received `X-Real-IP`, `X-Forwarded-For`, `X-Forwarded-Proto`) executing the real `15-rhenium-proxy.sh` and `prod.conf` across:
     - Normal IP (restored, `auth_limit` & `api_limit` trip on burst);
     - Exempt WebVPN IP `172.16.226.97` (restored, BOTH `auth_limit` & `api_limit` pass burst);
     - Untrusted direct peer spoofing `X-Forwarded-For: 172.16.226.97` + `X-Forwarded-Proto: https` (restoration rejected, proto falls back to `http`, rate limits enforced);
     - Trusted proxy forwarding spoofed `X-Forwarded-For: 172.16.226.97, 8.8.8.8` (stops at `8.8.8.8`, NOT exempt) and `10.2.3.4, 172.16.226.97` (stops at `172.16.226.97`, `10.2.3.4` never trusted);
     - Empty `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` & empty `NGINX_TRUSTED_PROXIES`;
     - Both allowed headers (`NGINX_REAL_IP_HEADER=X-Forwarded-For` and `NGINX_REAL_IP_HEADER=X-Real-IP`) and `X-Forwarded-Proto` (`https` vs `http` vs `https, http` vs invalid).
   - **Pre-deployment blocker rule**: If `nginx:1.27-alpine` cannot be executed locally (e.g., offline without cached image), the live Nginx proxy-chain runtime check MUST be reported as **UNVERIFIED (pre-deployment blocker)** — passing `15-rhenium-proxy.sh` text generation MUST NEVER substitute for live Nginx runtime verification before enabling production proxy/exemption.
3. **Offline Compose rendering matrix (no secret echo in logs)**:
   - Prod A (`.env.prod.example`), Prod B (synthetic placeholder values for ONLY the 4 `:?` required secrets `POSTGRES_PASSWORD`, `RABBITMQ_DEFAULT_PASS`, `GO_JUDGE_TOKEN`, `JUDGER_INTERNAL_TOKEN`, leaving all new vars unset so Compose injects explicit empty strings / defaults), Dev C (`.env.dev.example` and `.env.example`, plus custom `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` override). Assert positive & negative service receive sets and never print secrets in verification reports.

---

## 6. Production Cutover, Containment & Rollback Runbook

All production Compose commands MUST invoke the explicit compose file and env file (preserving the existing `COMPOSE_PROJECT_NAME` in `.env.prod.local` and appending `-f <override.yml>` for any active opt-in override such as `deploy/compose.legacy-hustoj.example.yml`):

```sh
COMPOSE="docker compose --env-file .env.prod.local -f deploy/compose.prod.yml"
```

Before every `stop` or `up`, run a read-only config preflight that inspects ONLY rendered `nginx` port binding and `{nginx, rhenium-api}` `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` values (never printing passwords or tokens to stdout/logs).

### 6.1 Port Handover (`80:80` -> Host Nginx -> `127.0.0.1:8080`)
1. Confirm `127.0.0.1:8080` is unoccupied on the host (`ss -tlnp`), verify `COMPOSE_PROJECT_NAME` matches the running deployment, and prepare `.env.prod.local` with `NGINX_HOST_BIND=127.0.0.1`, `NGINX_HOST_PORT=8080`, narrowed Mode 1 or Mode 2 `NGINX_TRUSTED_PROXIES`, and **`AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=` initially empty** (fail-closed during cutover). Run the read-only preflight check against `$COMPOSE config`.
2. Stop the old Docker `nginx` container binding `:80` (`$COMPOSE stop nginx`), then start/reload Host Nginx on `:80` proxying to `http://127.0.0.1:8080` per §1.2.
3. Build and recreate `rhenium-api` and `nginx` (`$COMPOSE up -d --build rhenium-api nginx`) and wait until BOTH containers report `healthy` (including `http://127.0.0.1:8080/health`).
4. Verify §1.2 Fail-Closed Pre-Enablement Gate on live normal + WebVPN test requests (confirming expected `login_log.ip`, `X-Forwarded-Proto=https`, and `user_ip_strategy` behavior).
5. **Non-atomic synchronized exemption enablement**: Because `$COMPOSE up -d rhenium-api nginx` recreates containers sequentially rather than atomically:
   - Pause/drain Host Nginx traffic for the site (maintenance/503 gate);
   - Set `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97` in `.env.prod.local` and run the read-only `$COMPOSE config` preflight asserting `{nginx, rhenium-api}` both receive `172.16.226.97` and `127.0.0.1:8080:80`;
   - Run `$COMPOSE up -d rhenium-api nginx`;
   - Wait until **both** `rhenium-api` and `nginx` report `healthy` AND verify container `/etc/nginx/conf.d/rhenium-proxy.inc` contains `172.16.226.97 1;` and `rhenium-api` loaded the matching state;
   - Only after both services are verified consistent and healthy, resume Host Nginx traffic. If **either** service fails to recreate or become healthy, **keep traffic paused** and execute §6.2 containment immediately.

### 6.2 Containment & Rollback
- **Immediate containment / emergency revocation (misidentified IP, partial enablement failure, or unexpected bypass)**:
  1. Pause Host Nginx traffic;
  2. Clear `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=` (empty) in `.env.prod.local` and run the read-only `$COMPOSE config` preflight asserting empty exemption on `{nginx, rhenium-api}` and loopback `127.0.0.1:8080:80`;
  3. Run `$COMPOSE up -d rhenium-api nginx`;
  4. Wait until **both** `rhenium-api` and `nginx` report `healthy` AND verify container `/etc/nginx/conf.d/rhenium-proxy.inc` contains only `default 0;` in `geo $rhenium_rate_limit_exempt` and `rhenium-api` enforces normal IP limits again;
  5. Only after both services match empty-exemption state and report `healthy`, resume Host Nginx traffic (if either fails, keep traffic paused).
- **Full rollback**:
  - NEVER automatically restore `0.0.0.0:80:80` direct public listening on Docker `nginx`!
  - Before rolling back `deploy/compose.prod.yml` or container images, confirm Host Nginx ownership of `:80` and public exposure boundaries; keep loopback publishing (`127.0.0.1:8080`) unless the operator explicitly stops Host Nginx and authorizes public binding, and re-verify both container healthchecks via `$COMPOSE ps` / `http://127.0.0.1:8080/health` before reopening traffic.
