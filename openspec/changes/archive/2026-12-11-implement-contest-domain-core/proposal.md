# Proposal: Implement `rhenium-contest` Core Domain

## Why

With identity/RBAC (`rhenium-user`) and the core problem bank (`rhenium-problem`) complete, Rhenium needs its ACM/ICPC competition domain (`rhenium-contest`) before `rhenium-submission` can unify practice and contest judging.

The legacy Java `contest-service` relied on removed `group` tables, dual-written `contest_record` state, split `/count` pagination endpoints, Redisson blocking locks, and non-standard penalty counting that penalized compile errors. Rebuilding `rhenium-contest` on `0001_init.sql` establishes clean three-mode enrollment (`public`/`protected`/`private`), three-tier contest administration (`contest:update:all`, creator `contest:update`, and `contest_collaborator` operational duties), contest-scoped problem limit overrides, official contest announcements, private 1-on-1 clarifications, and a single-source-of-truth ACM scoreboard backed by 15s Singleflight caching.

## What Changes

- **Core Error Codes & Scoreboard Cache Policy**:
  - Add `ErrorCode::ContestAccessDenied` (403), `ErrorCode::ContestNotificationNotFound` (404), and `ErrorCode::ClarificationNotFound` (404) in `rhenium-core`.
  - Set `RedisKey::ContestRank(_)` TTL to fixed `15s` (with `CacheClient::get_or_load` `moka` Singleflight) in `rhenium-infra`.
- **`rhenium-contest` Vertical Slices (26 REST operations, zero peer domain dependencies)**:
  - `contest/`: contest hall (`optional_auth`, hiding `is_visible = false` and uninvited `private` contests), contest overview, self-join (`public` one-click, `protected` Argon2id password check, `private` closed), admin list/detail/create/update (permanently no DELETE), batch user identifier resolution (`username`/`student_no`), participant roster CRUD (`contest_user`), and collaborator management (`contest_collaborator`).
  - `problem/`: contest problem lineup and contest-scoped statement view (`GET /api/contests/{id}/problems/{seq}`) serving hidden (`visibility = 2`) contest problems to authorized participants after `start_time` with `COALESCE(contest_problem.*, problem.*)` limit overrides, `problem_language ∩ contest_language` intersection (enforced non-empty on save), and targeted `ContestProblemLimits` cache invalidation.
  - `announcement/`: participant read and creator/collaborator/`:all` CRUD on `contest_notification`.
  - `clarification/`: participant Q&A thread creation and follow-ups during `running` window, staff replies and open/answered/closed status transitions, and per-side unread counter resets (`user_unread_count` / `admin_unread_count`).
  - `rank/`: standard ICPC real-time scoreboard computed from in-window `submission` rows (excluding `CompileError`/`SystemError`/`Cancelled`/`SubmittedFailed` from 20-minute wrong-attempt penalties, whole-minute floor, `hide_admin_in_rank` applied to both ranks and First Blood) plus admin contest statistics (`GET /api/admin/contests/{id}/statistics`).
  - `upload/`: `POST /api/admin/uploads/contest` under `authenticated_uploads` storing UUID images in `upload/contest/`.
- **API Assembly & Contract Cleanup**:
  - Mount 4 `rhenium-contest` route factories in `rhenium-api`; remove `/api/contest/ping`, `ContestSummaryDto`, `contracts/ts/ContestSummaryDto.ts`, and `ts-rs` from `rhenium-contest`.
  - Synchronize `contracts/openapi.json` (72 -> 97 operations), `contracts/ts/ErrorCode.ts`, and `frontend/src/api/generated/schema.d.ts`.

## Capabilities

### New Capabilities
- `contest-lifecycle-and-access`: Contest hall visibility, `public`/`protected`/`private` enrollment, pre-start/post-end content access matrix, permanent no-delete invariant, user resolution, and participant roster management.
- `contest-problems-and-collab`: Three-tier contest management (`:all`, creator, `contest_collaborator`), contest problem lineup & limit overrides, non-empty language intersection validation, contest announcements, and contest image upload.
- `contest-rank-and-clarifications`: Standard ICPC scoreboard aggregation with 15s Singleflight caching, admin contest statistics, and 1-on-1 clarification threads with unread tracking.

### Modified Capabilities
- `api-semantics`: Add `ContestAccessDenied`, `ContestNotificationNotFound`, and `ClarificationNotFound` error codes, and replace legacy `/api/contest/ping` & `ContestSummaryDto` with production contest routes.

## Impact

- Affected crates: `rhenium-core`, `rhenium-infra`, `rhenium-contest`, `rhenium-api` (zero new external crate dependencies).
- Affected contracts: `contracts/openapi.json` (72 -> 97 operations), `contracts/ts/ErrorCode.ts`, removal of `contracts/ts/ContestSummaryDto.ts`, `frontend/src/api/generated/schema.d.ts`.
