# Spec Delta

## ADDED Requirements

### Requirement: Session configuration exposes an explicit cookie Secure flag for HTTP dev and HTTPS prod
`ApiConfig` (`[auth.session]` in `config/api.example.toml` and `AUTH_SESSION_COOKIE_SECURE` environment override) MUST expose `cookie_secure: bool` defaulting to `false` so local HTTP development works while production HTTPS deployments enforce the `Secure` cookie attribute.

#### Scenario: Cookie Secure flag defaults to false and honors TOML and environment overrides
- **WHEN** `ApiConfig` loads with default settings
- **THEN** `auth.session.cookie_secure` is `false`
- **AND** setting `cookie_secure = true` in TOML or `AUTH_SESSION_COOKIE_SECURE=true` in the environment enables `Secure` on login/logout `Set-Cookie` headers
