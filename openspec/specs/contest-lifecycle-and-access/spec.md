# contest-lifecycle-and-access Specification

## Purpose

Define public contest hall visibility, three-mode enrollment (`public`, `protected`, `private`), pre-start and post-end content guards, permanent no-delete rules, user identifier resolution, and participant roster management.

## Requirements

### Requirement: Contest hall and overview enforce visibility, private isolation, and dynamic contest phase
`GET /api/contests` and `GET /api/contests/{id}` MUST run in the `authenticated` tier, compute `upcoming`/`running`/`ended` dynamically, and include `creator_username`, `creator_nickname`, `problem_count`, `updated_at`, and the caller's `solved_count` (distinct contest problems accepted during `[start_time, end_time]`). Hidden contests return HTTP 404 to non-staff; uninvited `private` contests stay hidden (`403` on overview); unjoined `protected` overviews omit `description`.

#### Scenario: Uninvited visitor requests a private or hidden contest
- **WHEN** a logged-in user outside `contest_user` and contest staff requests a `private` contest overview or a hidden contest
- **THEN** the hidden contest returns HTTP 404 `ErrorCode::ContestNotFound` and the visible `private` contest returns HTTP 403 `ErrorCode::ContestAccessDenied`

#### Scenario: Anonymous visitor browses contest hall
- **WHEN** an anonymous client requests `GET /api/contests`
- **THEN** the API rejects the request with HTTP 401 `AuthUnauthorized` before reaching the handler

#### Scenario: Authenticated visitor browses contest hall
- **WHEN** an authenticated client requests `GET /api/contests` or `GET /api/contests/{id}`
- **THEN** accessible contests include their dynamic phase, `has_password`, `creator_username`, `creator_nickname`, `problem_count`, `updated_at` (matching `contest.updated_at`), and caller `solved_count`

### Requirement: Contest enrollment enforces access modes, Argon2id passwords, and pre-start or post-end content access
`POST /api/contests/{id}/join` MUST reject ended contests (`403 ContestEnded`), `private` contests (`403 ContestRegisterClosed`), wrong `protected` passwords (`403 ContestPasswordInvalid` via Argon2id), and duplicate joins (`409 ContestAlreadyRegistered`). Non-staff requests before `start_time` MUST return `403 ContestNotStarted`; ended `public` contests allow open read-only review while `protected` and `private` stay `contest_user`-only.

#### Scenario: Participant joins a protected contest and attempts pre-start problem access
- **WHEN** an authenticated user joins an upcoming `protected` contest with the valid password and requests `GET /api/contests/{id}/problems` before `start_time`
- **THEN** `join` succeeds by inserting `contest_user`, and the pre-start problem request is rejected with HTTP 403 `ErrorCode::ContestNotStarted`

#### Scenario: Visitor reviews an ended public contest vs an ended protected contest
- **WHEN** an unjoined visitor requests `GET /api/contests/{id}/problems` or `/rank` after `end_time`
- **THEN** the `public` contest returns HTTP 200 read-only data whereas the `protected` contest rejects access with HTTP 401 or HTTP 403 `ErrorCode::ContestAccessDenied`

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

### Requirement: Classic contest detail sidebar displays formatted last-updated timestamp
The Classic contest detail page MUST format and display `homework.updated_at` in the "最近更新" row of its metadata sidebar.

#### Scenario: Classic contest detail page renders last-updated timestamp
- **WHEN** `homeworkDetail.vue` renders a contest overview with `updated_at = "2026-12-20T04:00:00Z"`
- **THEN** the "最近更新" field displays the formatted timestamp rather than an empty string

### Requirement: Classic contest administration uses contest terminology and shows creator nickname
Classic contest navigation, breadcrumbs, list and forms MUST use「比赛」for contest-facing labels that previously said「作业」. The admin contest list MUST show `creator_nickname`, fall back to nonblank `creator_username` and then `—`, and retain server paging, search, scope and authorized links.

#### Scenario: Staff navigate and browse the contest list
- **WHEN** staff open the contest management menu and browse or filter the admin contest list
- **THEN** menu, breadcrumb, list and create labels use「比赛」, and each row displays the creator nickname or the defined fallback with existing scope and paging
- **AND** user-entered titles and descriptions, route URLs and contest access rules retain their existing behavior

### Requirement: Classic contest create starts with a valid schedule and reports save outcomes
A fresh Classic contest draft MUST initialize its end two elapsed hours after the existing hour-rounded start and provide natural, plain-language Chinese tooltip descriptions on the access-mode `?` icon (`公开`, `私有`, `保护`). Edit and copy MUST hydrate source instants. The form MUST preserve valid draft values through failures, surface validation and API failures, submit the existing write request once per authorized save and return to the list after confirmed creation.

#### Scenario: Authorized create uses defaults without changing either date
- **WHEN** a caller with `contest:create` opens a fresh form, completes required fields including the lineup and saves without editing either date
- **THEN** the save sends exactly one create request with an end two hours after start, and a confirmed success returns to the management list

#### Scenario: Access-mode help icon displays natural descriptions for all three modes
- **WHEN** an administrator inspects the blue `?` help icon next to「比赛权限」on create or edit contest form
- **THEN** the tooltip clearly explains `公开`, `私有`, and `保护` visibility and join rules in natural Chinese

#### Scenario: Edit or copy retains loaded schedule and fields
- **WHEN** staff authorized for the respective operation load a contest to edit or copy
- **THEN** the date controls reflect the original UTC instants in local time and existing values populate the form
- **AND** the initial schedule default does not overwrite either supplied timestamp, a protected edit with the existing password left unchanged keeps it, and a protected copy requires a new password

#### Scenario: Invalid input is locatable before any write
- **WHEN** required values are missing, the end is invalid, equal to or earlier than start, or another form field fails local validation
- **THEN** the Classic form sends no write, identifies the failing field or relevant section, focuses or directs the user to it, and keeps the draft for correction

#### Scenario: Server rejection or unconfirmed outcome retains the draft
- **WHEN** a valid save receives a rejection or cannot confirm a response
- **THEN** the form shows a visible error near the save action, retains the draft, redirects only after confirmed creation, and identifies any edit steps already confirmed by the server

### Requirement: Contest participant roster identifies inactive account status
Contest participant roster cards MUST clearly display each user's username and show prominent disabled and expired status badges when applicable.

#### Scenario: Roster card shows username and applicable status badges
- **WHEN** staff views a contest roster containing a user with a student number and a disabled or expired account
- **THEN** the card clearly shows the username, shows the student number when distinct and the nickname, and displays the applicable 已禁用 and 已过期 badges

#### Scenario: Active roster account has no inactive status badge
- **WHEN** staff views a roster card for a non-disabled account whose expiration is null or in the future
- **THEN** the card shows no disabled or expired badge

### Requirement: Classic contest roster textarea prefills existing usernames and syncs target diff by user ID
The Classic contest roster textarea MUST prefill existing participants' usernames on load and reset, perform race-safe full-target sync by resolved `user_id`, preview edit-mode diffs, keep checkbox toggles set-preserving under cross-column collisions, and block saving while unresolved edits remain.

#### Scenario: Edit form prefills existing usernames and preserves untouched saves
- **WHEN** staff opens an existing contest with enrolled participants for editing and saves a non-roster field without changing the roster textarea
- **THEN** the roster textarea initially contains the existing participants' usernames one per line
- **AND** saving succeeds without requiring re-resolution and sends no participant add or remove requests

#### Scenario: Full-target resolve computes additions and removals strictly by user ID
- **WHEN** staff edits the roster textarea to keep one existing user via their student number, remove another existing user, and add a new user, then clicks「解析名单」
- **THEN** the user matched by student number is retained with no removal or re-addition
- **AND** the right-hand roster panel shows the new user marked「待新增」, the omitted existing user unchecked and marked「待移除」, and the diff summary counts before saving
- **AND** saving sends only the computed `user_id` additions and removals

#### Scenario: Stale or superseded in-flight resolve responses cannot commit or clear dirty state
- **WHEN** staff starts resolving textarea snapshot A, edits the textarea to snapshot B (or triggers a newer resolve, reset, or reload) before A's response settles, and the responses complete in any order or a later chunk fails
- **THEN** stale response A is discarded without modifying confirmed target participants or clearing snapshot B's unresolved state
- **AND** only the latest resolve whose captured input signature still matches the live textarea commits atomically

#### Scenario: Clearing the textarea and resolving marks all existing participants for removal
- **WHEN** staff clears the roster textarea on an existing contest and clicks「解析名单」
- **THEN** no user-resolve network request is sent
- **AND** all existing baseline participants remain visible on the right as unchecked「待移除」cards until saved or reset

#### Scenario: Right-hand checkbox toggles preserve the target user set even under cross-column identifier collisions
- **WHEN** staff unchecks a selected participant or re-checks a「待移除」participant on the right-hand panel, including when user A's `username` equals user B's `student_no` (or a single token resolves to both users) or when the textarea contains a non-ASCII lookalike token (such as `Kate` U+212A alongside user `kate`)
- **THEN** local token matching uses backend-isomorphic trim + ASCII-only username lowercase (never Unicode `toLowerCase()`) and exact case-sensitive `student_no`, so non-ASCII lookalikes never match or block appending a valid username while ASCII case variants (such as `KATE`) and trimmed inputs match
- **AND** the textarea is updated via token-to-`user_id` mapping so re-resolving the textarea reproduces the exact selected `user_id` set without adding or dropping another user (rewriting collateral users to an unambiguous identifier when lossless, or warning and blocking the toggle when no lossless representation exists)
- **AND** clicking「重置名单」restores the baseline participants and prefilled usernames

#### Scenario: Unresolved textarea edits block direct save until resolved
- **WHEN** staff modifies the roster textarea while the roster editor is active and clicks Save without clicking「解析名单」
- **THEN** no contest update or participant write request is sent
- **AND** the form displays a clear warning prompting staff to resolve the roster first and focuses the roster textarea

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

### Requirement: Classic contest introductions, edit previews, and announcements render local KaTeX math safely
Classic contest introductions, admin contest description editor previews, and contest announcements MUST render inline `$...$` and display `$$...$$` LaTeX math (including KaTeX geometric `<svg>`/`<path>`/`<line>` glyphs such as `\begin{cases}`, `\sqrt{x}`, and `\cancel{x}`) locally via bundled KaTeX without external CDN requests, faithfully fall back any disallowed tag/attribute or geometric drift to escaped original source, and keep outer Markdown strictly zero-SVG and zero-`style`.

#### Scenario: Contest introduction renders OJ complexity formulas and paragraph-adjacent display blocks cleanly
- **WHEN** a contest description or announcement contains inline formulas (`$10^9$`, `$3\times 10^7$`, `$n \le 10^5$`, `$O(n^2)$`, `$10^{10}$`, `$2\times10^9$`, `$9\times10^{18}$`), piecewise/extensible KaTeX formulas (`$$GPA = \begin{cases} 5 & S \ge 95 \\ 5 - 0.1(95 - S) & 60 \le S < 95 \\ 0 & 0 \le S < 60 \end{cases}$$`, `$\sqrt{x}$`, `$\underbrace{a+b}_{n}$`, `$\cancel{x}$`), display blocks adjacent to prose without blank lines (`前文\n$$a+b$$\n后文`), consecutive or multi-line display blocks, percentages (`10%`, `60%`), and C++ prose (`'\n'`)
- **THEN** `renderContestMarkdown` renders all valid formulas via bundled KaTeX (`class="katex"`, `class="katex-display"`) preserving KaTeX positioning styles and strictly validated geometric SVG primitives (path-based `\begin{cases}`/`\sqrt`/`\underbrace` with `viewBox` and `<path d>`, line-based `\cancel` with `<line x1/y1/x2/y2/stroke-width>` without requiring `viewBox`) while leaving surrounding prose, percentages, escaped `\$10^9$`, inline code, fenced code blocks, unclosed `$$`, and currency text (`$5 and $10`) literal

#### Scenario: Formulas requiring forbidden SVG or MathML tags fall back faithfully without losing symbols
- **WHEN** raw KaTeX output contains any disallowed tag outside `span`, `div`, `svg`, `path`, and `line` (such as `<math>`, `<foreignObject>`, `<use>`, `<image>`, `<script>`, `<animate>`, or `<a>`), carries any disallowed attribute (such as `onload` or `href` on an otherwise valid `<svg>`), omits required geometric attributes (`d` on `<path>`, `x1`..`y2` on `<line>`, `width`/`height` on `<svg>`), or loses/mutates any geometric element or key attribute during DOMPurify sanitization
- **THEN** the sanitizer detects the violation via pre-sanitization inert DOM inspection and pre/post geometric snapshot comparison and degrades that entire formula to escaped plain text preserving the original expression and delimiters without emitting partial/corrupted math or disallowed markup

#### Scenario: Contest Markdown previews remain offline and reject unsafe HTML or style injection
- **WHEN** a contest introduction, announcement, or editor preview contains raw HTML or SVG (`<script>`, `<svg onload="alert(1)">`, `<p style="position:fixed">`), fake slot markup (`<span data-math-slot="0"></span>`), unsafe links, or disallowed LaTeX commands (`\href{javascript:alert(1)}{x}`, `\htmlStyle{color:red}{x}`, `\rule{999999em}{999999em}`)
- **THEN** raw HTML and raw user `<svg>` are escaped, outer Markdown elements never retain `<svg>`, `style`, `role`, or `aria-*`, KaTeX runs with `trust: false`, `maxExpand: 1000`, and `maxSize: 10`, disallowed CSS declarations are stripped, and `MdPreview`/`MdEditor` keep `no-katex` with zero external CDN requests
