# site-notices Specification

## Purpose

Define public site announcement delivery and administrative notice lifecycle management with visibility filtering, pinning priority, Redis caching, and operation audit logging.

## Requirements

### Requirement: Public notice listing and detail expose only visible announcements in pinned priority order
`GET /api/notices` and `GET /api/notices/{id}` MUST run behind the global login wall (`authenticated` tier), expose only rows with `is_visible = TRUE`, order listings by `is_pinned DESC, pin_priority DESC, created_at DESC`, return HTTP 404 (`ErrorCode::NoticeNotFound`) when missing or hidden, and load default-page listings and details via `CacheClient::get_or_load_locked` keyed by `notices_global` / `notice_item` epochs.

#### Scenario: Public listing hides invisible notices and respects pin order
- **WHEN** an authenticated caller requests `GET /api/notices`
- **THEN** only visible notices are returned ordered by pinned status, descending `pin_priority`, and descending `created_at`

#### Scenario: Hidden notice returns 404 on public detail endpoint
- **WHEN** an authenticated caller requests `GET /api/notices/{id}` for a notice with `is_visible = FALSE`
- **THEN** the API responds with HTTP 404 and `ErrorCode::NoticeNotFound`

### Requirement: Administrative notice management enforces permissions, uniqueness, cache invalidation, and audit logging
`GET /api/admin/notices` MUST require `notice:view` and return all notices regardless of visibility. `POST /api/admin/notices`, `PUT /api/admin/notices/{id}`, and `DELETE /api/admin/notices/{id}` MUST require `notice:manage`, map duplicate notice titles (`uk_notice_title`) to HTTP 409 (`NoticeAlreadyExists`), record `operation_log` and bump `cache_epoch` (`notices_global`, `notice_item`) in the same transaction, and invalidate affected `NoticeList` and `NoticeInfo` keys post-commit.

#### Scenario: Creating a notice with a duplicate title fails with conflict
- **WHEN** an administrator with `notice:manage` posts a notice whose title already exists in `notice`
- **THEN** the API rejects the request with HTTP 409 (`ErrorCode::NoticeAlreadyExists`) without leaving partial audit rows or advancing `cache_epoch`

#### Scenario: Updating or deleting a notice invalidates public caches
- **WHEN** an administrator updates or deletes notice `N` via `/api/admin/notices/{N}`
- **THEN** the database change, `operation_log`, and `cache_epoch` bumps for `notices_global` and `notice_item(N)` commit atomically and `RedisKey::NoticeInfo(N)` and `RedisKey::NoticeList` are invalidated post-commit

### Requirement: Site notices and admin notice previews render local KaTeX math consistently
Public site notice pages and admin notice create/edit Markdown editor previews MUST both bind `renderNoticeMarkdown` with local bundled KaTeX rendering (including controlled geometric `<svg>`/`<path>`/`<line>` glyphs inside KaTeX slots and faithful fallback for disallowed tags) and zero external CDN requests.

#### Scenario: Public notice view and admin create/edit notice previews render math offline with matching sanitization
- **WHEN** a site notice contains inline `$...$`, block `$$...$$`, `\begin{cases}`, or `$\sqrt{x}$` math, site upload images, and escaped or unsafe raw HTML/SVG
- **THEN** `NoticePage.vue` and both the create and edit `<MdEditor>` previews in `NoticeList.vue` bind `renderNoticeMarkdown` independently (cleaning up cleanly across dialog switches and unmount without cross-contamination), render valid KaTeX math locally including geometric `<svg>`/`<path>`/`<line>` glyphs, keep zero external CDN requests, enforce `/api/uploads/site/` image scoping, and escape/strip unsafe outer HTML, raw `<svg>`, and disallowed attributes
