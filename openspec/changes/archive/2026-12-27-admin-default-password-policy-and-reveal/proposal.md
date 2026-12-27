# Proposal

## Why

The configured initial password currently requires a terminal period in addition to the site password policy. Operators also need an explicit way to view the configured value while resetting a user's password.

## What Changes

- Apply the standard password policy to `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` and accept compliant alphanumeric values.
- Add an authenticated, non-cacheable default-password read for users with `user:update`. Preserve the credential-free reset and explicit import responses.
- Add an on-demand reveal action to the Classic reset-password dialog, with hide and copy controls and transient plaintext state.

## Capabilities

### Modified Capabilities

- `user-admin-management` defines configuration validation and the authorized reveal API.
- `classic-admin-users` defines the reveal action, its cleanup, and the separate reset confirmation.

## Impact

This Level 3 change affects the Rust administration API, OpenAPI and generated frontend types, and the Classic reset-password dialog. Database migrations, deployment configuration, rotation, and changes to bulk import or generator UI are outside its scope.

The owner approved the scope and implementation on December 27, 2026 in room messages `87779059-ad28-48c7-ae1a-827ace0feb1a` and `56c01748-3970-4b79-8253-52789c5bfaf0`.
