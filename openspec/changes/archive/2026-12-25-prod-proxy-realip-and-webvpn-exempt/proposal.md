# Proposal: Production Reverse Proxy Real-IP Restoration and WebVPN Rate-Limit Exemption

## Problem

Production Rhenium runs behind a four-hop HTTP topology:

`University Upstream HTTPS Proxy -> Host Nginx -> Rhenium Docker Nginx -> rhenium-api`

In addition, off-campus users access the site through the university WebVPN server (`172.16.226.97`), which does not forward real client IP addresses. The current production deployment and login guard have three gaps under this topology:

1. **Port conflict and direct-exposure risk**: `deploy/compose.prod.yml` publishes container Nginx on `80:80`, conflicting with Host Nginx and allowing direct external access that bypasses Host Nginx.
2. **Broken client IP restoration and protocol preservation**: `deploy/nginx/prod.conf` has no `ngx_http_realip_module` configuration, overwrites `X-Real-IP` with `$remote_addr` (the proxy/bridge IP), and overwrites `X-Forwarded-Proto` with `$scheme` (`http`). Because `rhenium-api` reads `X-Real-IP` before `X-Forwarded-For`, every request collapses onto the proxy IP for both Nginx `limit_req` and backend `client_ip`, and `X-Forwarded-Proto` loses upstream `https`.
3. **Shared WebVPN IP throttled at both layers**: All WebVPN users present source IP `172.16.226.97`. Without an `.env`-configurable exemption list, concurrent WebVPN logins and API traffic trigger backend `LoginGuard` (`10/60s`) and Nginx `auth_limit` (`5r/s`) / `api_limit` (`30r/s`).

## Scope

1. **Backend login IP rate-limit exemption (`rhenium-infra`, `rhenium-auth`, `config/api.example.toml`)**:
   - Add `ip_exempt_list` to `LoginGuardConfig` (`[auth.login_guard]` in TOML) and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` environment override (`env > TOML > empty default`), validating canonical IPv4/IPv6 addresses and CIDRs fail-fast at startup.
   - Skip `check_ip_rate_limit` only when the normalized client IP matches the exempt list, while strictly preserving per-account failure lockouts, `login_log` IP auditing, and per-user `user_ip_strategy` / `user_ip_whitelist` checks across both `POST /api/auth/login` and `POST /api/auth/login/legacy`.
2. **Production container Nginx proxy & exemption wiring (`deploy/nginx/`, `deploy/docker/Dockerfile.web`)**:
   - Add an Alpine POSIX `sh` entrypoint script (`deploy/nginx/15-rhenium-proxy.sh`) installed into `/docker-entrypoint.d/15-rhenium-proxy.sh` that validates `NGINX_TRUSTED_PROXIES`, `NGINX_REAL_IP_HEADER`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` fail-fast and atomically generates `/etc/nginx/conf.d/rhenium-proxy.inc`.
   - Update `deploy/nginx/prod.conf` to include `rhenium-proxy.inc`, skip `auth_limit`/`api_limit` via empty `limit_req` key only for exempt post-`realip` IPs, preserve upstream `X-Forwarded-Proto` only when the direct TCP peer is a trusted proxy, and set `proxy_read_timeout 180s` / `proxy_send_timeout 180s` on API locations.
3. **Compose, rollout governance & environment templates (`deploy/compose.prod.yml`, `deploy/compose.dev.yml`, `.env*.example`)**:
   - Keep `rabbitmq` stateless without adding a `/var/lib/rabbitmq` volume (consistent with code-level `durable: false` and `delivery_mode: 1`).
   - Bind production container Nginx to `${NGINX_HOST_BIND:-127.0.0.1}:${NGINX_HOST_PORT:-8080}:80`, wire `NGINX_TRUSTED_PROXIES`, `NGINX_REAL_IP_HEADER`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, and add a `/health` container healthcheck.
   - Pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` to **exact receive sets**: `{nginx, rhenium-api}` in `deploy/compose.prod.yml`, and `{rhenium-api}` in `deploy/compose.dev.yml` (strictly excluded from `rhenium-judger` and all other services).
   - Set Owner-approved production defaults in `.env.prod.example` (`CORS_ALLOWED_ORIGINS=https://acm.ujn.edu.cn`, `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`, loopback `127.0.0.1:8080`, and candidate Docker bridge trusted proxies excluding `172.16.0.0/16`), plus explicit Host Nginx integration modes, cutover, and rollback runbook.

## Out of Scope

- Modifying Host Nginx configuration files outside the repository (governed via the operator integration checklist in `design.md`).
- Changing RabbitMQ durability or adding RabbitMQ data volumes.
- Exempting `user_ip_strategy` / `user_ip_whitelist` exam login restrictions or per-account failure lockouts for WebVPN IPs.
- Modifying submission rate limits (already keyed by `user_id`, not IP), frontend code, or Owner's unrelated `README.md` worktree edits.
- Connecting to university production servers or writing to any host PostgreSQL database.

## Affected Capabilities

- `auth-session` (modified requirements for `LoginGuard` IP rate-limit exemption and config wiring)
- `service-configuration` (added requirements for `LoginGuardConfig` exemption parsing, Compose service receive sets, and production Nginx proxy/exemption wiring)
