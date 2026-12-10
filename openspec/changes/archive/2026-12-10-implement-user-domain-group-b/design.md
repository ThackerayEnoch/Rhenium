# Design: User Domain Group B (Notices, Issues, System Config & Media Uploads)

## 1. Architecture & Deep Module Seams

Group B extends `backend/crates/rhenium-user` using the established vertical feature-sliced directory layout—no monolithic `dto.rs` and no new crate:

```text
backend/crates/rhenium-user/src/
├── notice/   # mod.rs (thin handlers + routes), service.rs (SQL/TX/cache/audit), dto.rs
├── issue/    # mod.rs, service.rs, dto.rs (visibility rules, status/priority guards, comments, issue_tag)
├── config/   # mod.rs, service.rs, dto.rs (public read + strict typed validation for known keys)
└── upload/   # mod.rs, service.rs, dto.rs (multipart parsing, StoragePaths validation, UUID atomic write, safe read)
```

External seams exposed by `rhenium-user/src/lib.rs` (narrow `FromRef<S>` bounds per route group):
- `notice_public_routes<S>()` → `PgPool`, `CacheClient` (`/api/notices`, `/api/notices/{id}`)
- `issue_optional_routes<S>()` → `PgPool` (`/api/issues`, `/api/issues/{id}` mounted in `optional_auth` tier)
- `issue_authenticated_routes<S>()` → `PgPool` (`POST /api/issues`, `PUT /api/issues/{id}`, `POST /api/issues/{id}/comments`)
- `system_public_routes<S>()` → `PgPool`, `CacheClient` (`/api/system/config`)
- `upload_public_routes<S>()` → `StoragePaths` (`/api/uploads/{category}/{filename}`)
- `upload_authenticated_routes<S>()` → `PgPool`, `CacheClient`, `StoragePaths` (`POST /api/users/me/avatar`, `POST /api/uploads/issue`, `POST /api/admin/uploads/site` with dedicated upload body limit)
- `admin_routes<S>()` extended with `notice::admin_routes`, `issue::admin_routes`, `config::admin_routes` (per-route `require_permission_middleware`).

## 2. HTTP Body Limit Isolation (Upload vs Standard JSON)

`HttpConfig.max_body_bytes` defaults to `2 MiB` to protect JSON endpoints, whereas `StorageConfig.max_image_bytes` defaults to `10 MiB`. Applying `RequestBodyLimitLayer::new(2 MiB)` globally in `http::apply_http_governance` would reject valid 3–10 MiB multipart uploads with HTTP 413 before `Multipart` runs.

**Design**:
- Extract `http::apply_http_governance_without_body_limit(router, governance)` in `backend/apps/rhenium-api/src/http.rs`; keep `apply_http_governance` delegating to it with standard `DefaultBodyLimit` + `RequestBodyLimitLayer` so all existing `http_tests` stay intact.
- Extend `RouteTiers<S>` with `authenticated_uploads: Option<Router<S>>` (requiring `require_auth_middleware` outside routes).
- In `assemble_four_tier_router`:
  - Apply standard `DefaultBodyLimit::max(http_limit)` + `RequestBodyLimitLayer::new(http_limit)` to `public`, `optional_auth`, `authenticated`, and `admin_monitor` tiers.
  - Apply `DefaultBodyLimit::max(upload_limit)` + `RequestBodyLimitLayer::new(upload_limit)` (where `upload_limit = storage.max_image_bytes().saturating_add(256 * 1024)`) exclusively to `authenticated_uploads`.

## 3. Endpoint Inventory (20 Operations)

| # | Tier | Method | Path | Permission / Guard | Cache / Audit / Notes |
|---|---|---|---|---|---|
| 1 | public | GET | `/api/notices` | none | `is_visible = TRUE`, `is_pinned DESC, pin_priority DESC, created_at DESC`; caches default page 1 (`page=1, page_size=20`) in `RedisKey::NoticeList` |
| 2 | public | GET | `/api/notices/{id}` | none | `is_visible = TRUE` else `404 NoticeNotFound`; cached in `RedisKey::NoticeInfo(id)` |
| 3 | auth | GET | `/api/admin/notices` | `notice:view` | all notices + optional escaped `keyword` ILIKE |
| 4 | auth | POST | `/api/admin/notices` | `notice:manage` | `201 Created`; `uk_notice_title` -> `409 NoticeAlreadyExists`; `operation_log`; invalidates `NoticeList` |
| 5 | auth | PUT | `/api/admin/notices/{id}` | `notice:manage` | `404 NoticeNotFound` / `409 NoticeAlreadyExists`; `operation_log`; invalidates `NoticeInfo(id)` + `NoticeList` |
| 6 | auth | DELETE | `/api/admin/notices/{id}` | `notice:manage` | `404 NoticeNotFound`; `operation_log`; invalidates `NoticeInfo(id)` + `NoticeList` |
| 7 | optional_auth | GET | `/api/issues` | `OptionalUser` | anonymous: `is_visible = TRUE`; logged-in: `is_visible = TRUE OR user_id = me`; `issue:view:all`/`sysadmin`: all; supports `status`, `priority`, `tag_id`, `keyword`, `mine` |
| 8 | optional_auth | GET | `/api/issues/{id}` | `OptionalUser` | enforces same visibility (`404 IssueNotFound` if missing or unauthorized private); returns tags + chronological comments |
| 9 | auth | POST | `/api/issues` | `CurrentUser` | `201 Created`; validates title (`1..=64`), description (`<=10000`), priority (`0..=2`), optional `tag_ids` (`<=10`, all exist in `tag`); atomic TX `issue` + `issue_tag` |
| 10 | auth | PUT | `/api/issues/{id}` | `CurrentUser` + owner or `issue:manage` | owner (while `status != 4`): title/description/`is_visible`/`tag_ids`/close (`status = 4`); `issue:manage`: full status `0..=4`, priority `0..=2`, visibility, content, tags + `operation_log`; unauthorized -> `403 PermResourceOwnershipRequired` |
| 11 | auth | DELETE | `/api/admin/issues/{id}` | `issue:manage` | atomic TX deleting `issue_comment` + `issue_tag` + `issue` + `operation_log`; `404 IssueNotFound` |
| 12 | auth | POST | `/api/issues/{id}/comments` | `CurrentUser` | `201 Created`; verifies actor can view issue; non-`issue:manage` cannot comment on closed (`status == 4`) issue (`400 BadRequest`) |
| 13 | auth | DELETE | `/api/admin/issues/{id}/comments/{comment_id}` | `issue:manage` | atomic TX deleting matching comment + `operation_log`; `404 IssueNotFound` |
| 14 | public | GET | `/api/system/config` | none | returns all `is_public = TRUE` entries as `BTreeMap<String, serde_json::Value>`; cached in `RedisKey::SystemConfigPublic` |
| 15 | auth | GET | `/api/admin/system-configs` | `system_config:view` | returns all rows (`key`, `value`, `description`, `is_public`, `updated_by`, `updated_at`) |
| 16 | auth | PUT | `/api/admin/system-configs/{key}` | `system_config:update` | updates existing keys only (`404 ConfigNotFound`); strict typed validation for `site.basic`, `auth.policy`, `home.banners`; atomic TX + `operation_log`; invalidates `SystemConfigPublic` |
| 17 | auth_upload | POST | `/api/users/me/avatar` | `CurrentUser` | multipart field `file`; `StoragePaths::validate_image_upload`; UUID filename in `upload/avatar/`; updates `user_account.avatar_url` to `/api/uploads/avatar/<file>`; invalidates `UserProfile(me)`; best-effort removes prior local avatar |
| 18 | auth_upload | POST | `/api/uploads/issue` | `CurrentUser` | multipart field `file`; validates & writes UUID filename in `upload/issue/`; returns `{ url, filename, content_type, size_bytes }` |
| 19 | auth_upload | POST | `/api/admin/uploads/site` | `CurrentUser` + (`system_config:update` OR `notice:manage` OR `sysadmin`) | validates & writes UUID filename in `upload/site/`; writes `operation_log`; returns `{ url, filename, content_type, size_bytes }` |
| 20 | public | GET | `/api/uploads/{category}/{filename}` | none | parses `UploadCategory` (`avatar`/`site`/`issue`/`problem`/`contest`); `resolve_existing_file_within`; verifies image extension/format; returns raw bytes with `Content-Type`, `X-Content-Type-Options: nosniff`, `Cache-Control: public, max-age=86400` |

## 4. Known `system_config` Schema Validation Rules

- `site.basic`: JSON object with non-empty `site_name` (`1..=64`), optional `subtitle` (`<=128`), optional `footer` (`<=256`); unknown fields rejected (`#[serde(deny_unknown_fields)]`).
- `auth.policy`: JSON object `{ allow_register: bool, require_student_no: bool }` (`#[serde(deny_unknown_fields)]`).
- `home.banners`: JSON object `{ items: Vec<{ image_url: String, link_url: Option<String>, title: Option<String> }> }` (`items.len() <= 20`; `image_url` non-empty `<= 255` starting with `/api/uploads/site/` or `https://` or `http://`; `deny_unknown_fields`).
- Any other pre-existing key in `system_config`: must be a JSON object (rejects null/primitive).

## 5. Pre-Agreed Testing Seams (Option A)

All tests follow Option A (`<= 150` lines inline; black-box tests in `tests/`):
1. **Infra Storage Seam** (`rhenium-infra/src/storage_tests.rs`): `UploadCategory::Avatar` parsing, `upload_dir(Avatar)`, and `ensure_base_dirs()` creating `upload/avatar`.
2. **Core Error Seam** (`rhenium-core/src/error.rs`): `ConfigNotFound` -> 404 and `NoticeAlreadyExists` -> 409 mappings.
3. **Pure Policy & Validation Seams** (`rhenium-user/tests/user_group_b.rs`):
   - `config`: strict validation of `site.basic`, `auth.policy`, `home.banners` (accepting valid shapes, rejecting missing/bad types/unknown fields/`javascript:` banner URLs/over-limit items).
   - `issue`: pure visibility predicate (`can_view_issue`), author vs admin update permission predicate (`can_update_issue`), closed-issue comment guard, status (`0..=4`) & priority (`0..=2`) bounds.
   - `notice`: title/content/pin_priority normalization & validation.
   - `upload`: real temp-dir `StoragePaths` upload/serve round-trip (`POST /api/uploads/issue`, `POST /api/admin/uploads/site`, `GET /api/uploads/{category}/{filename}` with PNG magic bytes, invalid magic bytes rejected 400, path traversal rejected 400, missing file 404, `X-Content-Type-Options: nosniff` present, old avatar local-file cleanup path parser safely ignoring external URLs/traversal).
4. **API Four-Tier + Upload Body-Limit Seam** (`rhenium-api/src/router_tests.rs` & `openapi.rs`):
   - `optional_auth` tier (`GET /api/issues`) passes anonymous requests cleanly, populates `OptionalUser(Some(...))` for valid sessions, and degrades invalid/expired tokens to `OptionalUser(None)` (consistent with `optional_auth_middleware`, while rejecting `?mine=true` with 401).
   - Standard JSON routes still enforce `http.max_body_bytes` (413), while upload tier accepts payloads above `http.max_body_bytes` up to `upload_limit` and rejects payloads above `upload_limit` (413) and unauthenticated uploads (401).
   - All 20 new routes are registered in OpenAPI with accurate security schemes and zero dangling `$ref`s.
