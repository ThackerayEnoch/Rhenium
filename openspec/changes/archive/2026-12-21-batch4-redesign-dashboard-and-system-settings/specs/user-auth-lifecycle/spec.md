# User authentication and profile delta

## ADDED Requirements

### Requirement: Registration policy is discoverable without signing in

`GET /api/auth/registration-policy` MUST be available without authentication, return only effective `allow_register` and `require_student_no`, and use `Cache-Control: no-store`. The registration POST MUST enforce the same policy.

#### Scenario: Registration requires a student number
- **WHEN** a visitor loads policy with registration open and student number required, then sends the registration POST without a meaningful student number
- **THEN** the policy marks it required and registration returns 400 `ValidationFailed` without creating account, role or statistics rows

#### Scenario: Registration closes
- **WHEN** a visitor queries policy and attempts registration after closure
- **THEN** the policy reports closure and the valid POST returns 403 without creating account, role or statistics rows
- **AND** existing login, logout, first-password change and permitted operator create/import remain available

### Requirement: Self-service profile changes follow the global profile policy

The profile update policy MUST gate `PUT /api/users/me` for nickname, email and profile edits while preserving existing field permissions. Administrative account management and authenticated password workflows remain governed by their existing policies.

#### Scenario: A profile edit is submitted while closed
- **WHEN** a signed-in user attempts a valid self-profile edit while the feature is disabled
- **THEN** the server returns 403 `FeatureDisabled` without altering user data or profile cache state
- **AND** permitted profile reads, administrative record changes and password flows remain available
