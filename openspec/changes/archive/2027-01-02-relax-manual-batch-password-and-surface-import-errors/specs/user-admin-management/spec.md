# user-admin-management Delta Specification

## MODIFIED Requirements

### Requirement: Batch initialization supports explicit uniform and random modes
Authorized callers MUST be able to select a server-configured fixed value, custom uniform value, browser-generated 10-character random value per row, or per-row manual password (`MANUAL_PER_ROW`). Non-manual modes and `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` MUST satisfy the strong password policy; `MANUAL_PER_ROW` MUST satisfy technical guardrails only. Explicit modes MUST exclude credentials from responses.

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
- **WHEN** an authorized caller submits `MANUAL_PER_ROW` with no batch `initial_password` and a per-row password that is non-empty after trimming whitespace, at most 128 Unicode characters, contains no control characters, and is not the case-insensitive trimmed reserved value `reset` (including short, numeric-only, letter-only, space-containing, or non-ASCII values that do not satisfy the strong password policy)
- **THEN** each account stores an Argon2id hash of the exact submitted row password, honors effective `need_change_password` without forcing server-restricted first-change mode, allows subsequent login with that password, and returns `generated_password = null`
- **AND** if `need_change_password` is enabled for a created account, its first-login password change still enforces the configured strong password policy
- **AND** if any row omits a password, supplies a blank/whitespace-only password, contains any control character, exceeds 128 Unicode characters, matches case-insensitive trimmed `reset`, or sets batch `initial_password`, the API rejects the entire batch with HTTP 400 `ValidationFailed` and a safe non-empty error message without creating accounts or echoing credentials

#### Scenario: A credential mode or format violates a restriction
- **WHEN** a custom value is missing, an incompatible field is supplied, fixed mode opts out of first change, random or custom input violates a format or strong-policy requirement, or manual per-row input violates its technical guardrails
- **THEN** the API rejects the batch before creating any account with a safe descriptive error message and without echoing any credential

#### Scenario: Restricted fixed configuration is unavailable
- **WHEN** fixed mode is requested and its server configuration is absent or fails the effective policy
- **THEN** the request returns HTTP 400 `INITIAL_PASSWORD_MODE_UNAVAILABLE` without writing accounts or revealing the configuration
- **AND** other modes remain available
