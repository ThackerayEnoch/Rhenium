## Why

An authorized rejudge batch can match zero submissions, for example when a problem has only contest submissions and the operator selects practice submissions. Reporting a missing submission makes this valid operation look like a broken reference. Contest clarification responses omit author avatars and participants lack a contest-scoped way to upload images. Legacy HUSTOJ login reports an unreadable session file as bad credentials, while ordinary users can see a Classic administration entry through the notice route.

## What Changes

- Return a successful zero-count result for empty rejudge batches and audit the attempt after the existing access checks. Preserve the single-submission missing-resource response and the 5,000-row limit.
- Include nullable author avatar URLs in clarification responses and add authenticated clarification image upload for contest managers and enrolled participants during the running phase.
- Report session-file open permission errors as HTTP 503 for legacy HUSTOJ login and record sanitized diagnostics.
- Require `notice:manage` for the Classic admin notices route and show the administration entry only when the session can access an implemented admin route.

## Capabilities

### Modified Capabilities

- `judge-result-and-rejudge` covers empty batch outcomes.
- `contest-rank-and-clarifications` covers author avatars and clarification image upload.
- `auth-session` covers legacy session-file diagnostics and error mapping.
- `classic-admin-users` covers the Classic administration entry and notice route permission.

## Impact

The change affects the submission, contest, and user crates, API OpenAPI registration, generated HTTP contracts, and Classic admin navigation and clarification consumers. Existing storage and database structures support the requested changes.
