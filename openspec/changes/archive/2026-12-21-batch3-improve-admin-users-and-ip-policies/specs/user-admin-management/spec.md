# Spec Delta

## MODIFIED Requirements

### Requirement: Batch user import is atomic and rejects duplicate usernames without silent overwrite

`POST /api/admin/users/import` MUST require `user:create`, accept 1–500 items, and write the accounts, related records and one operation audit entry atomically. Duplicate usernames within the batch or in storage MUST produce HTTP 409 `UserAlreadyExists`. Omitted mode MUST retain per-item explicit strong passwords or the legacy server generator, whose values appear only in the successful creation response.

#### Scenario: Batch import with an existing username aborts atomically

- **WHEN** an admin imports a batch where any username already exists in `user_account` or duplicates another row in the batch
- **THEN** the entire transaction rolls back with HTTP 409 (`ErrorCode::UserAlreadyExists`)
- **AND** no existing user is overwritten and no partial rows are persisted

#### Scenario: Batch import generates one-time strong passwords when omitted

- **WHEN** an admin uses a request that omits the batch mode and leaves a row's password omitted
- **THEN** the API generates a strong random password meeting the existing configured policy, stores the Argon2id hash and returns the generated value once in the response
- **AND** `password_initialized` is true only when the effective `need_change_password` is false, with the row setting taking precedence over the batch setting and both omitted resolving to true for `need_change_password`

#### Scenario: Concurrent batches overlap or a response is lost

- **WHEN** two requests attempt to create the same normalized username or reuse a non-null unique email or student number
- **THEN** uniqueness is enforced at commit and the conflicting batch creates zero accounts and no successful-operation audit entry
- **AND** replay of a committed batch cannot overwrite accounts or retrieve a previous credential result

## ADDED Requirements

### Requirement: Batch initialization supports explicit uniform and random modes

Authorized callers MUST be able to select a server-configured fixed value, a custom uniform value, or a browser-generated 10-character random alphanumeric value per row. The API MUST independently validate combinations and the effective password policy. Explicit modes MUST exclude credential values from the response.

#### Scenario: Custom uniform initialization passes validation

- **WHEN** an authorized caller submits the custom mode with a valid batch value and no per-row password
- **THEN** the same value initializes each account, each account stores an Argon2id hash, and the API returns no copy of that value

#### Scenario: Fixed initialization uses restricted server configuration

- **WHEN** an authorized caller requests fixed mode without any plaintext value and with a valid deployment configuration
- **THEN** each account uses the configured value, stores only its hash and requires server-enforced first change
- **AND** the browser receives no fixed value or reversible representation in any artifact, request or response

#### Scenario: An operator requests the ten-character random format

- **WHEN** an authorized caller submits random mode with a password for each row and no batch password
- **THEN** the API verifies each value has ten ASCII alphanumerics, at least one letter and digit, excludes 0, O, o, 1, I and l, and satisfies the effective policy
- **AND** the API returns the confirmed account identities without returning any submitted value

#### Scenario: A credential mode or format violates a restriction

- **WHEN** a custom value is missing, an incompatible field is supplied, fixed mode opts out of first change, or random or custom input violates a format or policy requirement
- **THEN** the API rejects the batch before creating any account with a safe error and without echoing any credential

#### Scenario: Restricted fixed configuration is unavailable

- **WHEN** fixed mode is requested and its server configuration is absent or fails the effective policy
- **THEN** the request returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing accounts or revealing the configuration
- **AND** other modes remain available

### Requirement: Bulk creation protects transient credential material

The system MUST keep plaintext out of logs, telemetry, caches and persistent application data. Plaintext is limited to restricted provisioning configuration, authorized request processing, the legacy one-time response, and transient client state for the approved per-row random export.

#### Scenario: A successful response or failure is inspected

- **WHEN** an import succeeds or returns a validation, conflict, authorization or infrastructure error
- **THEN** approved legacy server-generated values appear only in the successful creation response with no-store caching semantics, and explicit modes return account data without any credential
- **AND** error bodies, audit records and operational telemetry contain no password or reversible credential representation
