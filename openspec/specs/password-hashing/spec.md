# Password Hashing Specification

## Purpose

Define Rhenium's password hashing, legacy format compatibility, silent rehash signaling, and async worker offloading requirements so new accounts use Argon2id while migrating legacy BCrypt and MD5 credentials safely.

## Requirements

### Requirement: New password hashes always use Argon2id
The authentication module MUST hash all newly created, updated, or rehashed passwords using `Argon2id` encoded in standard PHC string format (`$argon2id$...`) with a cryptographically random salt.

#### Scenario: Hashing a plaintext password
- **WHEN** a caller hashes a plaintext password through the password module
- **THEN** the returned hash string starts with `$argon2id$`
- **AND** hashing the same plaintext twice produces distinct salts and distinct hash strings
- **AND** verifying the original plaintext against the returned hash yields `Verified`

### Requirement: Verification supports legacy BCrypt and MD5 formats with rehash signaling
The password module MUST verify stored hashes in `Argon2id`, `{bcrypt}` or bare BCrypt (`$2a$`, `$2b$`, `$2y$`), legacy HustOJ/UJNOJ `{md5}` (`Base64(SHA1_raw(MD5_hex(plain) || salt4) || salt4)`), and bare 32-character hexadecimal MD5 formats using constant-time digest comparison, and MUST signal rehash whenever a non-current or legacy format verifies.

#### Scenario: Verifying a legacy HustOJ `{md5}` hash
- **WHEN** a caller verifies the matching plaintext against a stored `{md5}<base64>` hash
- **THEN** verification succeeds with `VerifiedNeedsRehash`
- **AND** verifying a wrong password against the same hash returns `Invalid`

#### Scenario: Verifying a bare 32-character hex MD5 hash
- **WHEN** a caller verifies the matching plaintext against a stored 32-character hex MD5 digest (case-insensitive)
- **THEN** verification succeeds with `VerifiedNeedsRehash`
- **AND** verifying a wrong password against the same hash returns `Invalid`

#### Scenario: Verifying `{bcrypt}` and prefixless BCrypt hashes
- **WHEN** a caller verifies the matching plaintext against a `{bcrypt}$2...` hash or a bare `$2a$`/`$2b$`/`$2y$` hash
- **THEN** verification succeeds with `VerifiedNeedsRehash`

#### Scenario: Rejecting malformed or unknown hash formats
- **WHEN** a stored password string is empty, malformed, or uses an unsupported prefix
- **THEN** verification returns `Invalid` without panicking or disclosing the stored format

### Requirement: CPU-intensive password operations do not block async worker threads
Async password hashing and verification entry points MUST offload CPU-bound work via `tokio::task::spawn_blocking`.

#### Scenario: Async hash and verify round-trip
- **WHEN** a caller awaits the async hash and verify helpers in a Tokio runtime
- **THEN** both complete on blocking worker threads and return the expected `VerifyOutcome`

### Requirement: Password length bounds are configurable within safe security limits
Password strength validation MUST support validated `PasswordPolicyConfig` length bounds (`min_len`, `max_len`) while enforcing mandatory security limits (`min_len >= 8`, `max_len >= min_len`, `max_len <= 128`).

#### Scenario: Rejecting weakened or inverted password length bounds
- **WHEN** password policy configuration sets `min_len < 8`, `max_len < min_len`, or `max_len > 128`
- **THEN** configuration validation returns an error and refuses to apply the invalid policy

#### Scenario: Custom length bounds enforce configured password length window
- **WHEN** password policy configuration sets `min_len = 12` and `max_len = 64`
- **THEN** a 10-character alphanumeric password is rejected with `ValidationFailed`
- **AND** a 12-character alphanumeric password passes validation
