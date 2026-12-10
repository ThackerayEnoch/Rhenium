# Change Proposal: Implement User Domain Group B (Notices, Issues, System Config & Media Uploads)

## Why

Group A (`2026-12-09-implement-user-domain-core`, commit `20d1c6a`) delivered authentication, profile/ranking, admin user management, RBAC, and security auditing. Rhenium's remaining user-facing platform capabilities defined in `db/migrations/0001_init.sql`—site notices, user issue tracking with comments/tags, dynamic system configuration management, and validated avatar/site/issue image uploads—are not yet exposed over HTTP, and `rhenium-api`'s `optional_auth` route tier and per-upload body-size limit remain unwired.

## What Changes

- **Core & Infra Primitives**:
  - Add `ErrorCode::ConfigNotFound` (HTTP 404) and `ErrorCode::NoticeAlreadyExists` (HTTP 409) in `backend/crates/rhenium-core/src/error.rs`.
  - Add `UploadCategory::Avatar` (`upload/avatar`) to `backend/crates/rhenium-infra/src/storage.rs` and include it in `StoragePaths::ensure_base_dirs()`.
  - Add workspace-existing `tokio` and `uuid` dependencies to `backend/crates/rhenium-user/Cargo.toml` (zero new external crates).
- **Vertical Sub-Modules in `rhenium-user`** (20 new HTTP operations, zero monolithic `dto.rs`):
  - `notice/`: public visible notice list/detail (cached via `RedisKey::NoticeList` / `NoticeInfo`) and admin `notice:view` / `notice:manage` CRUD with `operation_log` and cache invalidation.
  - `issue/`: `optional_auth` issue listing/detail with visibility isolation (public vs owner vs `issue:view:all`), authenticated issue creation/update/commenting, existing `tag` binding (`issue_tag`, no tag CRUD), and `issue:manage` status/priority/visibility updates and moderation deletion with `operation_log`.
  - `config/`: public `GET /api/system/config` (`is_public = TRUE`, cached via `RedisKey::SystemConfigPublic`) and admin `system_config:view` / `system_config:update` with strict typed validation for known keys (`site.basic`, `auth.policy`, `home.banners`), `operation_log`, and cache invalidation.
  - `upload/`: authenticated avatar upload (`POST /api/users/me/avatar` updating `user_account.avatar_url`, invalidating `UserProfile`, best-effort old-file cleanup), issue image upload (`POST /api/uploads/issue`), admin site image upload (`POST /api/admin/uploads/site` requiring `system_config:update` or `notice:manage`), and safe public read endpoint (`GET /api/uploads/{category}/{filename}` with `resolve_existing_file_within`, verified `Content-Type`, and `X-Content-Type-Options: nosniff`).
- **API Assembly & Contracts**:
  - Wire `optional_auth` tier in `backend/apps/rhenium-api/src/main.rs` and separate multipart upload body limits (`storage.max_image_bytes + 256 KiB`) from standard JSON `http.max_body_bytes` (default 2 MiB) in `backend/apps/rhenium-api/src/http.rs`.
  - Register all 20 new operations and DTO schemas in `backend/apps/rhenium-api/src/openapi.rs`, add offline four-tier `oneshot` tests in `router_tests.rs`, and regenerate contracts via `make sync-contracts`.

## Out of Scope

- Database schema migrations (all five tables already exist in `0001_init.sql`).
- RBAC role-permission seed changes (existing 6 roles and 34 permissions remain unchanged).
- Tag catalog CRUD (`tag` management belongs to future `rhenium-problem`).
- User, problem, or contest deletion (permanently forbidden platform invariant).
- Frontend UI pages (frontend consumes regenerated `schema.d.ts` in a later phase).

## Capabilities

### New Capabilities
- `site-notices`: Public and administrative site announcement lifecycle with pinning, visibility, caching, and operation auditing.
- `issue-tracker`: Visibility-scoped user issue submission, threaded comments, existing tag association, and administrative moderation.
- `system-configuration`: Public site configuration delivery and strictly validated administrative updates with cache invalidation.
- `media-uploads`: Validated disk-backed avatar, site, and issue image uploads with path-safe static serving and dedicated body limits.

### Modified Capabilities
- `api-semantics`: Add `ErrorCode::ConfigNotFound` and `ErrorCode::NoticeAlreadyExists`, wire production `optional_auth` tier, and isolate multipart upload body limits from standard JSON body limits.
