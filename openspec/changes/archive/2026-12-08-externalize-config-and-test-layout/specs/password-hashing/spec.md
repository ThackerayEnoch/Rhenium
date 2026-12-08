# Spec Delta

## ADDED Requirements

### Requirement: Password length bounds are configurable within safe security limits
Password strength validation MUST support validated `PasswordPolicyConfig` length bounds (`min_len`, `max_len`) while enforcing mandatory security limits (`min_len >= 8`, `max_len >= min_len`, `max_len <= 128`).

#### Scenario: Rejecting weakened or inverted password length bounds
- **WHEN** password policy configuration sets `min_len < 8`, `max_len < min_len`, or `max_len > 128`
- **THEN** configuration validation returns an error and refuses to apply the invalid policy

#### Scenario: Custom length bounds enforce configured password length window
- **WHEN** password policy configuration sets `min_len = 12` and `max_len = 64`
- **THEN** a 10-character alphanumeric password is rejected with `ValidationFailed`
- **AND** a 12-character alphanumeric password passes validation
