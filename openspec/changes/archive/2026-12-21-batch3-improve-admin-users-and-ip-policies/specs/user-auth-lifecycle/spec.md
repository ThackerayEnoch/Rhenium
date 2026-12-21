# Spec Delta

## MODIFIED Requirements

### Requirement: Logout and self password changes invalidate active sessions cleanly

Logout MUST revoke the presented session idempotently and clear its cookie. Normal password change MUST verify the old password, enforce policy, revoke sessions, and clear the cookie. First change MUST require an uninitialized account and set it initialized. First change MUST retain an unrestricted session's TTL, or revoke all previous sessions and clear the cookie for a restricted account.

#### Scenario: Self password change revokes session and clears cookie

- **WHEN** an authenticated user submits their valid current password and a valid new strong password to `PUT /api/users/me/password`
- **THEN** `password_hash` is updated to Argon2id, the user's active session is revoked in `SessionStore`, and the response clears the Authorization cookie

#### Scenario: First-time password change rejects already-initialized accounts

- **WHEN** an authenticated user with `password_initialized == true` calls `PUT /api/users/me/password/first`
- **THEN** the API rejects the request with HTTP 400 (`ErrorCode::BadRequest`) without modifying the stored hash

#### Scenario: A restricted account completes first change

- **WHEN** the restricted account submits a policy-compliant new password different from its initial password through `PUT /api/users/me/password/first`
- **THEN** the API atomically replaces the hash, initializes the password and removes the first-change restriction
- **AND** previously issued sessions cannot access authenticated operations, even on other API nodes, and the client must sign in again with the new password

### Requirement: Personal profile endpoints enforce field whitelists and nickname permission

For an unrestricted authenticated user, `GET /api/users/me` MUST return the existing full personal details (`id`, `username`, `nickname`, `email`, `student_no`, `avatar_url`, `profile`, `password_initialized`, `roles`, `perms`, statistics). `PUT /api/users/me` MUST restrict changes to nickname with `user:update:nickname`, email and whitelisted profile fields (school, major, real_name, signature), and invalidate the user's profile cache after commit.

#### Scenario: Changing nickname without permission is denied

- **WHEN** an authenticated user lacking `user:update:nickname` (and not `sysadmin`) attempts to change their nickname via `PUT /api/users/me`
- **THEN** the API rejects the update with HTTP 403 (`ErrorCode::PermForbidden`)

## ADDED Requirements

### Requirement: Fixed-initial accounts use restricted sessions until first change

A new account created using the configured fixed mode MUST receive a restricted session after a successful login until its initial password is changed. A restricted session MUST only authorize `PUT /api/users/me/password/first` and retain the ability to log out through `POST /api/auth/logout`. Public operations keep their anonymous access rules. First change MUST NOT be treated as proof of identity.

#### Scenario: A restricted token is presented to a business operation

- **WHEN** a valid restricted Cookie or Bearer session attempts a protected operation or presents itself to an optionally authenticated operation
- **THEN** except for the permitted first-change operation, the API responds with HTTP 403 `AUTH_FIRST_PASSWORD_REQUIRED` and does not expose business data or execute the handler
- **AND** no role or permission can grant further business access to that session

#### Scenario: A restricted login is restored after a page reload

- **WHEN** a user logs in with a valid fixed initial password or reloads the client while the restricted session remains valid
- **THEN** login indicates first change is required, or the existing personal-profile probe reports the restriction, and the interface routes to first change and supports logout

#### Scenario: An existing uninitialized account has no fixed-mode restriction

- **WHEN** an account created by the existing flow has an uninitialized password but was not created with the restricted fixed mode
- **THEN** its existing authenticated access and first-change session behavior remain available
