## ADDED Requirements

### Requirement: Legacy HUSTOJ login distinguishes file permission failures from invalid sessions

When opening the selected HUSTOJ session file returns `PermissionDenied`, the API MUST return HTTP 503 `SERVICE_UNAVAILABLE`. Invalid or missing sessions and missing MySQL users MUST still produce HTTP 401 `AUTH_INVALID_CREDENTIALS`. Structured warnings for cookie validation, session-file failures, and account lookup failures MUST use sanitized reason values and omit cookie values, session bytes, passwords, and connection credentials.

#### Scenario: The session file is present but cannot be opened by the API

- **WHEN** the legacy session directory is accessible and opening the selected session file fails with `PermissionDenied`
- **THEN** the API returns HTTP 503, records `session_file_permission_denied`, and issues no login session

#### Scenario: The session file is missing

- **WHEN** the session directory is accessible and all cookie validation succeeds but the session file is absent
- **THEN** the API returns HTTP 401, records `session_file_not_found`, and issues no login session
