## MODIFIED Requirements

### Requirement: Admin contest lifecycle prohibits deletion and supports identifier resolution and roster management
Admin contest endpoints MUST support listing, inspecting, creating (`contest:create`), and updating (`FullManage` only) contests with `DELETE /api/admin/contests/{id}` unmounted. Staff MUST be able to resolve existing users and add or remove existing accounts (single or batch up to 1,000 per transaction, including disabled/expired) as `contest_user` participants, while collaborators MUST remain active-account-only and all participant mutations MUST be audited.

#### Scenario: Attempting to delete a contest is rejected at router level
- **WHEN** any caller (including `sysadmin`) sends `DELETE /api/admin/contests/{id}`
- **THEN** no delete handler exists and the router returns HTTP 405 Method Not Allowed

#### Scenario: Resolve disabled or expired existing accounts for participant enrollment
- **WHEN** staff submits an existing account username or student number to `POST /api/admin/contests/users/resolve`
- **THEN** the account appears in `matched` regardless of disabled or expired status and its original identifiers are not reported as unmatched

#### Scenario: Resolve usernames case-insensitively and student numbers after trimming
- **WHEN** staff submits a username with surrounding spaces or differing ASCII letter case (such as `"  Alice  "` for `alice`), an unmatched raw string (such as `"  nobody  "`), or a trimmed case-sensitive student number
- **THEN** matching existing accounts appear once in `matched` (deduplicated by `user_id`), matched inputs are excluded from unmatched lists, and each unmatched input is returned verbatim (preserving its original submitted string) independently per column without cross-column suppression

#### Scenario: Add disabled or expired existing users as participants
- **WHEN** authorized staff adds an existing disabled-only or expired-only user through `POST /api/admin/contests/{id}/participants` or includes the user in `POST /api/admin/contests` `participant_ids`
- **THEN** the contest participant roster includes the user
- **AND** enrolling a disabled or expired account in `contest_user` does not bypass authentication: login attempts by that disabled or expired account continue to be rejected and establish no session, while an active collaborator still authenticates normally

#### Scenario: Batch remove contest participants in a single transaction
- **WHEN** authorized staff (`FullManage` or `Collaborator` with `contest:update*`) submits 1 to 1,000 `user_ids` to `POST /api/admin/contests/{id}/participants/batch-remove`
- **THEN** all matching `contest_user` rows for that contest (and never other contests) are removed idempotently in a single transaction, including partial-overlap and all-non-enrolled batches
- **AND** exactly one `operation_log` audit entry is recorded with deduplicated `user_ids`, sorted `removed_user_ids`, and exact server deleted `removed_count`, `contest_rel` and `contest_rank` cache epochs bump once, an audit or epoch write failure rolls back the delete without invalidating Redis, and `DELETE /api/admin/contests/{id}/participants/{user_id}` remains supported

#### Scenario: Batch remove enforces authorization before count bounds on deserializable requests
- **WHEN** an unauthenticated caller, a viewer without management rights, or an unrelated user submits a deserializable `POST /api/admin/contests/{id}/participants/batch-remove` request (including empty `user_ids`), or an authorized manager submits 0 or more than 1,000 raw `user_ids` (including 1,001 duplicates)
- **THEN** unauthorized callers are rejected with HTTP 401 or HTTP 403 before payload count validation
- **AND** authorized managers with empty or >1,000 raw `user_ids` are rejected with HTTP 400 `ErrorCode::ValidationFailed`

#### Scenario: Collaborator assignment rejects disabled or expired users
- **WHEN** staff assigns a disabled or expired user through `PUT /api/admin/contests/{id}/collaborators` or `POST /api/admin/contests` `collaborator_ids`
- **THEN** the mutation is rejected and the user is not assigned as a collaborator

## ADDED Requirements

### Requirement: Classic contest edit save chunks large participant writes and reconciles partial failures visibly
Classic contest edit save MUST lock roster edits during submission, chunk participant additions and batch removals at most 1,000 `user_id`s per request, reconcile partial failures or lost responses against live server state before skipping writes without removing unrelated concurrent additions, and display honest request-coverage summaries visibly on failure.

#### Scenario: Edit save batches removals and chunks rosters exceeding 1,000 users
- **WHEN** staff edits an existing contest with additions and removals (including sets exceeding 1,000 `user_id`s) and clicks Save
- **THEN** roster controls remain locked during save, additions are sent in chunks of at most 1,000 via `POST /api/admin/contests/{id}/participants`, and removals are sent in chunks of at most 1,000 via `POST /api/admin/contests/{id}/participants/batch-remove`
- **AND** confirmed feedback summarizes request coverage (`已确认添加请求覆盖 N 人` / `已确认移除请求覆盖 M 人`) without claiming exact server row counts or listing individual user IDs

#### Scenario: Partial failure or unconfirmed response reconciles safely on retry and renders visible status
- **WHEN** an edit save succeeds on earlier chunk(s) and encounters a provable client rejection (such as HTTP 400/403) or an unconfirmed outcome (such as backend HTTP 408 timeout JSON, HTTP 5xx/504, network error, or lost response) on a later chunk
- **THEN** remaining chunks stop immediately (no automatic resend of unknown chunks), no conflicting success toast is emitted, and a visible alert panel near Save details confirmed coverage (excluding the failed/unconfirmed chunk), distinguishes definitive rejection (「失败」) from unconfirmed outcome (「结果待核对」—including HTTP 408 and 5xx), and reports skipped count
- **AND** on the next Save (whether keeping the target or reverting/editing it), the form re-reads live server participants before zero-diff checks, reconciles only the pending IDs (preserving unrelated users added concurrently by other admins), blocks fake success if re-read fails, and sends only the remaining delta (zero resend when re-read confirms commit)

#### Scenario: Fresh contest create guards participant count above single-request limit
- **WHEN** staff attempts to create a new non-public contest with more than 1,000 selected participants
- **THEN** the form blocks submission locally with a clear validation message focusing the roster section and sends no create request
