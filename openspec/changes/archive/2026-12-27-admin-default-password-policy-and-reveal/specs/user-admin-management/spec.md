## ADDED Requirements

### Requirement: Authorized admins can explicitly reveal the configured default password

`GET /api/admin/users/default-password` MUST require an authenticated, unrestricted session and `user:update`. The successful response MUST use `Cache-Control: no-store` and put the configured plaintext in `data.password` using `AdminDefaultPasswordDto`. The API MUST keep the value out of logs, audit records, caches and errors.

#### Scenario: Authorized admin requests a valid configured password
- **WHEN** an authenticated admin with `user:update` and an unrestricted session requests the default password and configuration is valid
- **THEN** the API responds HTTP 200 with `Cache-Control: no-store` and the exact configured value in `data.password`
- **AND** the read does not change any account or disclose the value through logs or audit records

#### Scenario: Reset and fixed-mode import remain credential-free
- **WHEN** an authorized admin sends `PUT /api/admin/users/{id}` or selects `OWNER_DEFAULT` for `POST /api/admin/users/import`
- **THEN** success responses contain no credentials, and the existing one-time response for passwords generated in legacy import mode remains available

#### Scenario: Authorized admin requests an unavailable password
- **WHEN** the configured default password is absent or fails the effective policy
- **THEN** the API responds HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without disclosing configuration

#### Scenario: Caller fails authentication or authorization
- **WHEN** the caller is unauthenticated
- **THEN** the API responds HTTP 401
- **AND** an authenticated caller lacking `user:update` or using a restricted first-password session receives HTTP 403 without disclosure

## MODIFIED Requirements

### Requirement: Batch initialization supports explicit uniform and random modes
Authorized callers MUST be able to select a server-configured fixed value, a custom uniform value, a browser-generated 10-character random alphanumeric value per row, or an explicit per-row manual password (`MANUAL_PER_ROW`). The API MUST independently validate combinations and the effective password policy, and explicit modes MUST exclude credential values from responses. `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` MUST pass the standard password policy.

#### Scenario: Custom uniform initialization passes validation
- **WHEN** an authorized caller submits the custom mode with a valid batch value and no per-row password
- **THEN** the same value initializes each account, each account stores an Argon2id hash, and the API returns no copy of that value

#### Scenario: Fixed initialization uses restricted server configuration
- **WHEN** an authorized caller requests fixed mode without any plaintext value and with a deployment value that passes policy, including a compliant alphanumeric value
- **THEN** each account uses the configured value, stores only its hash and requires server-enforced first change
- **AND** the API accepts a compliant value without a trailing period. The default policy requires 8–64 printable ASCII characters without whitespace, including at least one ASCII letter and one ASCII digit, with the case-insensitive reserved value `reset` excluded.
- **AND** the import request and response contain no fixed value or reversible representation

#### Scenario: An operator requests the ten-character random format
- **WHEN** an authorized caller submits random mode with a password for each row and no batch password
- **THEN** the API verifies each value has ten ASCII alphanumerics, at least one letter and digit, excludes 0, O, o, 1, I and l, and satisfies the effective policy
- **AND** the API returns the confirmed account identities without returning any submitted value

#### Scenario: Per-row manual initialization validates every password without returning credentials
- **WHEN** an authorized caller submits `MANUAL_PER_ROW` with no batch `initial_password` and an explicit strong password on every row
- **THEN** each account stores an Argon2id hash of its row password, honors effective `need_change_password`, and returns `generated_password = null`
- **AND** if any row omits a password, supplies a weak or reserved value, or sets batch `initial_password`, the API rejects the entire batch with HTTP 400 `ValidationFailed` without creating accounts or echoing credentials

#### Scenario: A credential mode or format violates a restriction
- **WHEN** a custom value is missing, an incompatible field is supplied, fixed mode opts out of first change, or random or custom input violates a format or policy requirement
- **THEN** the API rejects the batch before creating any account with a safe error and without echoing any credential

#### Scenario: Restricted fixed configuration is unavailable
- **WHEN** fixed mode is requested and its server configuration is absent or fails the effective policy
- **THEN** the request returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing accounts or revealing the configuration
- **AND** other modes remain available
