# Spec Delta

## ADDED Requirements

### Requirement: Session lifecycle timings are driven by validated configuration
The session store MUST read its session TTL (`token_ttl_secs`) and sliding renewal threshold (`renew_threshold_secs`) from validated configuration rather than hardcoded constants, and MUST reject configurations where `token_ttl_secs == 0`, `renew_threshold_secs == 0`, or `renew_threshold_secs >= token_ttl_secs`.

#### Scenario: Issuing and renewing a session with custom TTL and renewal threshold
- **WHEN** `SessionStore` is configured with `token_ttl_secs = 7200` and `renew_threshold_secs = 1200`
- **THEN** newly issued sessions expire 7200 seconds after issuance
- **AND** reading a session with remaining TTL above 1200 seconds does not extend its expiry
- **AND** reading a session with remaining TTL at or below 1200 seconds extends its expiry back to 7200 seconds

#### Scenario: Rejecting invalid session timing configuration
- **WHEN** session configuration has `token_ttl_secs = 0`, `renew_threshold_secs = 0`, or `renew_threshold_secs >= token_ttl_secs`
- **THEN** configuration validation returns an error before the session store is constructed

### Requirement: API wires validated login guard configuration from service configuration
The API process MUST construct its login guard using the validated `auth.login_guard` settings from API configuration rather than relying solely on hardcoded defaults.

#### Scenario: Custom login guard thresholds loaded from configuration
- **WHEN** API configuration specifies custom positive values for `max_fail_attempts`, `fail_window_secs`, `ip_rate_limit`, and `ip_window_secs`
- **THEN** the constructed login guard enforces those configured thresholds and windows
- **AND** zero values for any login guard field fail configuration validation at startup
