# Proposal

## Why

The legacy login endpoint rejects existing local accounts that share a verified HUSTOJ username unless a binding already exists. Item 64 (owner decision e1282) allows those users to sign in while retaining explicit binding precedence and protecting system administrator accounts.

## What Changes

- Resolve explicit bindings first and reject dangling bindings.
- Allow a same-name local account through PostgreSQL login policy when the account has neither a `sysadmin` role binding nor a binding to another legacy identity. Existing-account resolution uses PostgreSQL reads and leaves the binding table untouched.
- Recheck exclusions with the account row locked. Keep the four-year legacy lifetime check and atomic account creation for identities missing from both local lookups.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `user-auth-lifecycle` covers legacy account resolution, concurrent login and the resulting session.

## Impact

The change affects the legacy login handler, its shared session finalizer, the response description in generated OpenAPI bindings, and legacy login tests. The existing request and response shapes, schema, and import preflight support this behavior.
