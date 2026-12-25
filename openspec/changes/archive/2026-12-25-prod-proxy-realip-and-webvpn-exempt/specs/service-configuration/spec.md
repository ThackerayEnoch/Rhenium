# Delta Specification: service-configuration

## ADDED Requirements

### Requirement: Login guard configuration supports validated IP rate-limit exemption lists
`ApiConfig` (`[auth.login_guard]` `ip_exempt_list` in `config/api.example.toml` and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` env override) MUST load a validated list of canonical IPv4 or pure colon-hex IPv6 addresses/CIDRs (`prefix >= 1`, zero host bits, no leading zeros, no dotted-quad IPv6, excluding `::ffff:0:0/96`), defaulting to empty with `env > TOML > default` precedence and fail-fast startup validation. `JudgerConfig` MUST reject `[auth]` and ignore `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`.

#### Scenario: Exempt IP list precedence and canonical validation
- **WHEN** `ApiConfig` loads `[auth.login_guard]` with `ip_exempt_list = ["172.16.226.97", "10.10.0.0/16"]` from TOML and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` is unset
- **THEN** `auth.login_guard.ip_exempt_list` contains the validated entries
- **AND** setting `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST="172.16.226.97, 2001:db8::/32"` overrides the TOML list
- **AND** setting `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=""` clears the TOML list to empty

#### Scenario: Invalid exempt IP entries fail fast at startup
- **WHEN** `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` or TOML `ip_exempt_list` contains `"0.0.0.0/0"`, `"::/0"`, `"172.16.226.97/24"`, `"2001:db8::1/32"`, `"::ffff:172.16.226.97"`, `"::ffff:ac10:e261"`, `"2001:db8::192.0.2.1"`, `"172.16.226.97,"`, `"01.2.3.4"`, or `"not-an-ip"`
- **THEN** `ApiConfig` loading returns an error and refuses to start silently

### Requirement: Compose stacks wire loopback production Nginx publishing and exact exemption receive sets
`deploy/compose.prod.yml` MUST publish `nginx` on `"${NGINX_HOST_BIND:-127.0.0.1}:${NGINX_HOST_PORT:-8080}:80"` with a `/health` healthcheck, pass `NGINX_TRUSTED_PROXIES` and `NGINX_REAL_IP_HEADER` to `nginx`, pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` to exact receive set `{nginx, rhenium-api}`, and keep `rabbitmq` without a data volume. `deploy/compose.dev.yml` MUST pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` only to `{rhenium-api}`.

#### Scenario: Production Compose renders approved defaults and minimal required-secret fallback cleanly
- **WHEN** `deploy/compose.prod.yml` is rendered offline with `.env.prod.example`
- **THEN** `nginx` binds `127.0.0.1:8080:80`, declares a `/health` healthcheck, and receives `NGINX_TRUSTED_PROXIES` (excluding `172.16.0.0/16`), `NGINX_REAL_IP_HEADER=X-Forwarded-For`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`
- **AND** `rhenium-api` receives `CORS_ALLOWED_ORIGINS=https://acm.ujn.edu.cn`, `AUTH_SESSION_COOKIE_SECURE=true`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`
- **AND** `rhenium-judger` and all other services receive no `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, `DATABASE_URL`, or `REDIS_URL`, and `rabbitmq` mounts no `/var/lib/rabbitmq` volume
- **AND** when rendered with synthetic placeholders for only the four `:?` required secrets and all new variables unset, `nginx` defaults to `127.0.0.1:8080:80` and `X-Forwarded-For`, while `{nginx, rhenium-api}` receive explicit empty-string `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=""`

#### Scenario: Development Compose passes AUTH_LOGIN_GUARD_IP_EXEMPT_LIST only to rhenium-api
- **WHEN** `deploy/compose.dev.yml` is rendered offline with `.env.dev.example` or `.env.example`
- **THEN** `rhenium-api` is the sole service receiving `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, while `rhenium-judger`, `nginx`, and all other dev services omit it

### Requirement: Production Nginx restores trusted-proxy client IPs and exempts configured IPs from rate limits
`deploy/nginx/15-rhenium-proxy.sh` MUST validate `NGINX_TRUSTED_PROXIES`, `NGINX_REAL_IP_HEADER`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` with the same canonical grammar as Rust fail-fast before atomically writing `/etc/nginx/conf.d/rhenium-proxy.inc`. `deploy/nginx/prod.conf` MUST restore client IPs via `real_ip_recursive on`, exempt matching post-`realip` IPs from `auth_limit` and `api_limit`, honor `X-Forwarded-Proto` only from trusted TCP peers, and set 180s API proxy timeouts.

#### Scenario: Nginx proxy entrypoint rejects injection or malformed entries and renders valid directives
- **WHEN** `deploy/nginx/15-rhenium-proxy.sh` executes with valid `NGINX_TRUSTED_PROXIES`, `NGINX_REAL_IP_HEADER`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`
- **THEN** it atomically writes valid `set_real_ip_from`, `real_ip_header`, `real_ip_recursive on`, `geo $realip_remote_addr $rhenium_from_trusted_proxy`, and `geo $rhenium_rate_limit_exempt` directives
- **AND** when given any invalid entry from the shared canonical vector (including dotted-quad IPv6, `/0`, non-canonical CIDR, disallowed header, or directive injection), it exits non-zero without overwriting the target file

#### Scenario: Isolated Nginx runtime enforces restoration, spoofing rejection, dual rate limits, and protocol trust
- **WHEN** `nginx:1.27-alpine` runs the generated `rhenium-proxy.inc` and `deploy/nginx/prod.conf` against an isolated synthetic echo upstream
- **THEN** a normal client behind a trusted proxy receives its restored `X-Real-IP` and trips both `auth_limit` and `api_limit` on burst, whereas WebVPN `172.16.226.97` receives `X-Real-IP: 172.16.226.97` and passes both bursts
- **AND** an untrusted direct peer spoofing `X-Forwarded-For: 172.16.226.97` and `X-Forwarded-Proto: https` keeps its peer IP, receives `X-Forwarded-Proto: http`, and remains rate-limited
- **AND** a trusted proxy forwarding `172.16.226.97, 8.8.8.8` resolves to non-exempt `8.8.8.8`, and `10.2.3.4, 172.16.226.97` stops at `172.16.226.97` without trusting `10.2.3.4`
- **AND** both `X-Forwarded-For` and `X-Real-IP` real-IP header modes and empty lists behave as specified; if the container runtime image is unavailable offline, this runtime check MUST be reported as UNVERIFIED and treated as a pre-deployment blocker
