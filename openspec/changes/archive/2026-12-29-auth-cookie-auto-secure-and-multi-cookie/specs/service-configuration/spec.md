## MODIFIED Requirements

### Requirement: Session configuration exposes an explicit cookie Secure flag for HTTP dev and HTTPS prod
The API MUST apply `[auth.session].cookie_secure` (`false`, `true`, or `"auto"`, default `false`; overridden by `AUTH_SESSION_COOKIE_SECURE`) to all session cookie issuance, renewal, and clearing, failing startup on invalid values. Deployments using `auto` with `trust_proxy_headers=true` MUST expose `rhenium-api` only behind controlled edge Nginx overwriting `X-Forwarded-Proto`.

#### Scenario: Cookie Secure flag defaults to false and honors TOML and environment overrides
- **WHEN** the API loads without a TOML or environment cookie Secure setting
- **THEN** it uses `false`
- **AND** TOML boolean `true`/`false` or ASCII case-insensitive `"auto"` overrides the default
- **AND** trimmed ASCII case-insensitive `AUTH_SESSION_COOKIE_SECURE` (`true`, `false`, `auto`) overrides TOML

#### Scenario: Fixed Secure modes apply on every transport
- **WHEN** the cookie Secure mode is `true` or `false` and the API writes or clears a session cookie
- **THEN** the cookie includes `Secure` for `true` and omits it for `false`, regardless of transport

#### Scenario: Auto uses the first forwarded protocol when proxy headers are trusted
- **WHEN** the cookie Secure mode is `auto` and proxy headers are trusted behind controlled edge Nginx
- **THEN** the API uses the first non-empty trimmed token from readable UTF-8 `X-Forwarded-Proto` values in header order
- **AND** `https` enables `Secure` and `http` omits it, with ASCII case-insensitive matching
- **AND** absent, non-UTF-8, or unrecognized protocol information falls back to the request URI scheme

#### Scenario: Auto ignores forwarded protocol when proxy headers are not trusted
- **WHEN** the cookie Secure mode is `auto` and proxy headers are not trusted
- **THEN** the API includes `Secure` only when the request URI scheme is HTTPS

#### Scenario: Browser-equivalent RFC 6265bis cookie persistence under Auto mode
- **WHEN** an RFC 6265bis §5.7 compliant client logs in over clean HTTP (with `X-Forwarded-Proto: http`) or trusted HTTPS (with `X-Forwarded-Proto: https`) under `auto` mode
- **THEN** the client stores the issued session cookie and the subsequent request on the same scheme authenticates the same user
- **AND** when the same host already stores a `Secure` cookie from an earlier HTTPS session and the client retries over plain HTTP, the non-`Secure` HTTP `Set-Cookie` is rejected by RFC 6265bis §5.7 step 16 (same-host HTTPS-to-HTTP downgrade is unsupported; recovery requires returning to HTTPS or clearing the site's cookies)

#### Scenario: Unsupported cookie Secure values fail startup
- **WHEN** the TOML setting is an unsupported type or string, or the environment override is empty or has a value other than `true`, `false`, or `auto`
- **THEN** API configuration loading returns an error

### Requirement: Compose stacks wire loopback production Nginx publishing and exact exemption receive sets
`deploy/compose.prod.yml` MUST publish `nginx` on `"${NGINX_HOST_BIND:-127.0.0.1}:${NGINX_HOST_PORT:-8080}:80"` with a `/health` healthcheck, pass `NGINX_TRUSTED_PROXIES` and `NGINX_REAL_IP_HEADER` to `nginx`, pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` to exact receive set `{nginx, rhenium-api}`, and keep `rabbitmq` without a data volume. `deploy/compose.dev.yml` MUST pass `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST` only to `{rhenium-api}`.

#### Scenario: Production Compose renders approved defaults and minimal required-secret fallback cleanly
- **WHEN** `deploy/compose.prod.yml` is rendered offline with `.env.prod.example`
- **THEN** `nginx` binds `127.0.0.1:8080:80`, declares a `/health` healthcheck, and receives `NGINX_TRUSTED_PROXIES` (excluding `172.16.0.0/16`), `NGINX_REAL_IP_HEADER=X-Forwarded-For`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`
- **AND** `rhenium-api` receives `CORS_ALLOWED_ORIGINS=https://acm.ujn.edu.cn`, `AUTH_SESSION_COOKIE_SECURE=auto`, and `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=172.16.226.97`
- **AND** `rhenium-judger` and all other services receive no `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, `AUTH_SESSION_COOKIE_SECURE`, `DATABASE_URL`, or `REDIS_URL`, and `rabbitmq` mounts no `/var/lib/rabbitmq` volume
- **AND** when rendered with synthetic placeholders for only the four `:?` required secrets and all new variables unset, `nginx` defaults to `127.0.0.1:8080:80` and `X-Forwarded-For`, `rhenium-api` defaults `AUTH_SESSION_COOKIE_SECURE=auto`, and `{nginx, rhenium-api}` receive explicit empty-string `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=""`

#### Scenario: Development Compose passes AUTH_LOGIN_GUARD_IP_EXEMPT_LIST only to rhenium-api
- **WHEN** `deploy/compose.dev.yml` is rendered offline with `.env.dev.example` or `.env.example`
- **THEN** `rhenium-api` is the sole service receiving `AUTH_LOGIN_GUARD_IP_EXEMPT_LIST`, while `rhenium-judger`, `nginx`, and all other dev services omit it

## ADDED Requirements

### Requirement: Production Compose defaults the API cookie Secure mode to auto
`deploy/compose.prod.yml` MUST set `AUTH_SESSION_COOKIE_SECURE` for `rhenium-api` only and default it to `auto` when unset, while honoring explicit `true` and `false` overrides. `.env.prod.example` MUST document the `auto` default, note that existing `.env.prod.local` overrides pinned to `true` are not changed automatically, and note rollback scope.

#### Scenario: Render production Compose across example, unset, true, and false overrides
- **WHEN** `deploy/compose.prod.yml` renders with `.env.prod.example`, with `AUTH_SESSION_COOKIE_SECURE` unset, with `AUTH_SESSION_COOKIE_SECURE=true`, and with `AUTH_SESSION_COOKIE_SECURE=false`
- **THEN** only `rhenium-api` receives `AUTH_SESSION_COOKIE_SECURE`
- **AND** the rendered values are `auto`, `auto`, `true`, and `false` respectively
