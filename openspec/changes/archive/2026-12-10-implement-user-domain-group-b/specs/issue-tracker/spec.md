# Issue Tracker Specification

## Purpose

Define visibility-scoped user feedback issues, threaded issue comments, existing tag association, and administrative issue moderation.

## ADDED Requirements

### Requirement: Issue read endpoints enforce visibility across anonymous, authenticated, and privileged callers
`GET /api/issues` and `GET /api/issues/{id}` MUST run in the `optional_auth` tier. Anonymous callers MUST see only `is_visible = TRUE` issues; authenticated callers without `issue:view:all` MUST see `is_visible = TRUE` issues plus their own issues; callers with `issue:view:all` (or `sysadmin`) MUST see all issues. Requesting a missing or unauthorized hidden issue MUST return HTTP 404 (`ErrorCode::IssueNotFound`).

#### Scenario: Private issue is hidden from other users but visible to its author and moderators
- **WHEN** user B (without `issue:view:all`) requests `GET /api/issues/{id}` for user A's private issue (`is_visible = FALSE`)
- **THEN** the API responds with HTTP 404 (`ErrorCode::IssueNotFound`)
- **AND** user A or a user with `issue:view:all` receives HTTP 200 with full issue details, tags, and chronological comments

### Requirement: Authenticated users can create issues, comment on open issues, and update or close their own issues
`POST /api/issues` MUST require authentication, validate title, priority (`0..=2`), and optional existing `tag_ids`, and create `issue` and `issue_tag` atomically (HTTP 201). `POST /api/issues/{id}/comments` MUST require view access and reject comments on closed (`status = 4`) issues for non-`issue:manage` callers (HTTP 400). `PUT /api/issues/{id}` MUST let authors edit or close their open issues and reject unauthorized non-owners with HTTP 403 (`ErrorCode::PermResourceOwnershipRequired`).

#### Scenario: Non-moderator cannot comment on a closed issue
- **WHEN** an authenticated user without `issue:manage` posts a comment to an issue whose `status` is `4`
- **THEN** the API rejects the request with HTTP 400 (`ErrorCode::BadRequest`)

#### Scenario: Author updates or closes own open issue while another user is rejected
- **WHEN** the issue author updates title or sets `status = 4` on their open issue via `PUT /api/issues/{id}`
- **THEN** the change persists and returns HTTP 200
- **AND** another non-manager user attempting the same update receives HTTP 403 (`ErrorCode::PermResourceOwnershipRequired`)

### Requirement: Moderators with issue:manage can triage status, priority, visibility, and delete abusive content
Callers with `issue:manage` MUST be permitted to update issue `status` (`0..=4`), `priority` (`0..=2`), visibility, and tags via `PUT /api/issues/{id}`, delete issues via `DELETE /api/admin/issues/{id}` (atomically removing `issue_comment`, `issue_tag`, and `issue`), and delete comments via `DELETE /api/admin/issues/{id}/comments/{comment_id}`. Every moderation write MUST record an `operation_log` row in the same transaction.

#### Scenario: Moderator deletes an issue with its comments and tags atomically
- **WHEN** an administrator with `issue:manage` calls `DELETE /api/admin/issues/{id}`
- **THEN** the issue, its comments, its `issue_tag` bindings, and an `operation_log` row are updated in a single transaction
