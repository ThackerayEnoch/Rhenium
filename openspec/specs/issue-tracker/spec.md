# issue-tracker Specification

## Purpose

Define visibility-scoped user feedback issues, threaded issue comments, existing tag association, and administrative issue moderation.

## Requirements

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

### Requirement: Issue listing supports excluding closed issues and Classic feedback hides them by default
`GET /api/issues` MUST accept an optional boolean `exclude_closed` query parameter (defaulting to `false`) that omits `status = 4` issues from both total count and page items when `true`. The Classic feedback page MUST hide closed issues by default (`exclude_closed = true`) while providing a toggle to display them and allowing explicit selection of status `4` (`已关闭`).

#### Scenario: Calling GET /api/issues with exclude_closed=true omits closed issues
- **WHEN** a caller requests `GET /api/issues?exclude_closed=true` while both open (`status = 0..=3`) and closed (`status = 4`) visible issues exist
- **THEN** the response total and items contain only non-closed issues
- **AND** omitting `exclude_closed` continues returning all statuses including `status = 4`

#### Scenario: Classic feedback page hides closed issues by default and honors toggle or explicit status 4
- **WHEN** `IssueReport.vue` loads initially
- **THEN** it requests `GET /api/issues` with `exclude_closed = true`
- **AND** enabling the show-closed toggle or explicitly choosing status `已关闭 (4)` omits `exclude_closed = true` so closed issues are displayed

### Requirement: The feedback policy gates ordinary writes and preserves moderation

When feedback is closed, all new issues, owner-level edits and closures, and ordinary replies MUST be rejected. All roles MUST be prohibited from uploading new issue attachments. Existing issue and attachment reads and authorized `issue:manage` text moderation of existing issues MUST remain available.

Existing create, owner edit or closure, and ordinary reply requirements apply only after policy admission.

#### Scenario: A reader attempts ordinary feedback writes after closure
- **WHEN** an otherwise authorized caller tries to create an issue, edit or close an owned issue, comment as a non-moderator, or upload an issue image
- **THEN** the disabled action returns 403 `FeatureDisabled` without changing issues, labels, replies, files or cache state
- **AND** permitted issue and attachment reads continue

#### Scenario: A moderator handles an existing issue while feedback is closed
- **WHEN** a caller with `issue:manage` edits, changes status, replies with text or performs an authorized deletion on an existing issue
- **THEN** the moderation action continues to follow existing authorization, validation and audit rules
- **AND** attempts by that moderator or a sysadmin to upload a new attachment return 403 `FeatureDisabled` without creating a file
- **AND** existing issue-attachment reads enforce their original access rules

### Requirement: Issue descriptions and comments render local KaTeX math safely
Issue tracker descriptions, comments, and editor previews MUST render inline `$...$` and display `$$...$$` LaTeX math (including KaTeX geometric `<svg>`/`<path>`/`<line>` glyphs such as `\begin{cases}` and `\sqrt{x}`) locally via the shared hardened KaTeX pipeline, faithfully fall back any non-geometric/disallowed tag to escaped original source, and preserve strict zero-SVG/zero-`style` outer-Markdown sanitization on untrusted user content.

#### Scenario: Issue post renders math, preserves SVG-formula meaning via fallback, and neutralizes untrusted markup
- **WHEN** an authenticated user authors an issue or comment containing `$O(n \log n)$`, `\begin{cases}`, `$\sqrt{x}$`, raw `<svg onload="alert(1)">`, raw HTML, disallowed images, or untrusted LaTeX commands (`\htmlStyle`, `\href{javascript:...}`)
- **THEN** `renderIssueMarkdown` and staged-image previews render valid KaTeX math with strictly validated geometric `<svg>`/`<path>`/`<line>` glyphs (degrading any disallowed/non-geometric tag cleanly to escaped original text with delimiters), keep only allowed issue/draft images, escape raw user `<svg>` and HTML, and block outer `<svg>`/`style` injection and unsafe LaTeX execution
