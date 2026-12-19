## ADDED Requirements

### Requirement: API configuration externalizes distributed cache lock and authz TTL settings
`ApiConfig` MUST expose a validated `[cache]` section (`v2_read_enabled`, `lock_lease_ms` in `2000..=60000`, `lock_renew_interval_ms` with `>= 250` and `renew * 2 < lease`, `lock_wait_budget_ms`, `loader_deadline_ms`, `negative_ttl_secs`, `authz_max_ttl_secs` in `1..=900`) in `config/api.example.toml` with `CACHE_*` environment overrides, failing fast on invalid bounds, while `JudgerConfig` MUST reject `[cache]`.

#### Scenario: API validates coupled [cache] settings and judger rejects [cache]
- **WHEN** `ApiConfig` loads `[cache]` with `CACHE_LOCK_LEASE_MS=5000`, `CACHE_LOCK_RENEW_INTERVAL_MS=1500`, and `CACHE_AUTHZ_MAX_TTL_SECS=900`
- **THEN** environment overrides take precedence over TOML and defaults, invalid bounds (such as `lock_renew_interval_ms * 2 >= lock_lease_ms` or `authz_max_ttl_secs > 900`) fail fast at startup, and `JudgerConfig` rejects TOML files containing `[cache]`
