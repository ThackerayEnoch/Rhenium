# Proposal

## Why

Contest staff cannot reliably resolve expired or disabled accounts for participant enrollment, and the roster UI obscures usernames and account status. The change makes existing accounts manageable as participants while preserving active-account requirements for collaborator privileges and sign-in.

## What Changes

- Resolve existing users regardless of account disabled or expiration status, with ASCII-case-insensitive username matching and trimmed, case-sensitive student-number matching.
- Expose server-computed disabled and expired status on contest user DTOs and display these statuses alongside clear identity details in participant roster cards.
- Allow any existing account to be enrolled as a participant while keeping collaborator assignment limited to active accounts.
- Correct unmatched-identifier reporting when either supplied identifier matches a user, and prevent inactive accounts from being selected as collaborators.
- Update the OpenAPI-generated contracts after backend implementation. Frontend implementation is assigned to Gemini after this Level 3 change is reviewed.

## Capabilities

### New Capabilities

### Modified Capabilities

- `contest-lifecycle-and-access`: Define participant account-status display and resolution/enrollment rules while preserving active-only collaborator assignment.

## Impact

Backend contest user DTOs, identifier resolution, participant and collaborator validation, participant roster queries, OpenAPI schema generation and contract verification. Gemini owns the frontend changes after review. Login and session access control are outside this change's behavior and must remain unchanged.
