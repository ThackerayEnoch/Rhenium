# contest-rank-and-clarifications Specification

## Purpose

Define the standard ICPC real-time scoreboard calculation, 15-second Singleflight caching, administrative contest statistics, and 1-on-1 clarification threads with unread counters.

## Requirements

### Requirement: Real-time ACM scoreboard enforces standard ICPC penalties, contest time window, and admin exclusion
Scoreboard reads MUST check access before using a 5-second distributed-lock cache and return server/cached/expiry timestamps plus row usernames/nicknames. Rank in-window submissions by ICPC rules, ignoring post-AC and non-penalized verdicts, flooring solve minutes, penalizing only solved problems, then ordering by solved count, penalty, exact last-AC time, and user ID. With `hide_admin_in_rank` true, omit creator, collaborators, and users holding any enabled role except `user`.

#### Scenario: Compile error before AC adds zero penalty while WA adds 20 minutes
- **WHEN** a participant submits one `CompileError`, one `WrongAnswer`, and one `Accepted` at minute 15 on problem A
- **THEN** problem A records 1 solved problem with `15 + 20 = 35` penalty minutes (ignoring the `CompileError`)

#### Scenario: Submissions after a participant's first AC do not affect penalty, rank, or First Blood
- **WHEN** a participant solves problem A at minute 10 and later submits `WrongAnswer` and another `Accepted` at minutes 20 and 25 within the contest window
- **THEN** problem A retains the first AC solve time (minute 10) with zero additional penalty, unchanged `last_ac_at`, and unchanged First Blood attribution

#### Scenario: Tied solved count and total penalty rank earlier last-AC timestamp first
- **WHEN** participant A (higher `user_id`) solves P1 at minute 10 with 1 penalized WA (`30` mins) and P2 at minute 20 with 0 WA (`20` mins, total `50` mins, `last_ac_at = +20m`) and later submits a duplicate `Accepted` at minute 45, while participant B (lower `user_id`) solves P1 at minute 10 (0 WA) and P2 at minute 40 (0 WA, total `50` mins, `last_ac_at = +40m`)
- **THEN** participant A ranks ahead of participant B because `last_ac_at` is earlier (`+20m < +40m`) and unaffected by the minute-45 post-AC submission
- **AND** when two participants tie on `solved_count`, `total_penalty_mins`, and floored solve minutes, an earlier exact `last_ac_at` timestamp still ranks first

#### Scenario: Hidden admin first AC does not take First Blood from participants
- **WHEN** `hide_admin_in_rank` is `true` and a user holding an enabled non-`user` role solves problem A at minute 5 before participant U solves it at minute 12
- **THEN** the staff user is omitted from the scoreboard and participant U receives `is_first_blood = true`

#### Scenario: Scoreboard response, cache validity, and publish TTL share one absolute deadline
- **WHEN** an authorized caller requests `GET /api/contests/{id}/rank` while `v2_read_enabled` is true and cache publish is delayed before Redis write
- **THEN** each row includes `user_id`, `username`, and `nickname`, and `cache_expires_at` matches the cache envelope `valid_until_ms` and remaining Redis publish TTL so reads before `cache_expires_at` reuse the snapshot and the first refresh after `cache_expires_at` never hits the expired snapshot
- **AND** when `v2_read_enabled` is false, `cache_expires_at` equals `server_time` so refresh is immediately available

#### Scenario: Ordinary terminal judge results coalesce within the 5-second scoreboard cache window
- **WHEN** `v2_read_enabled` is true, Redis and PostgreSQL are healthy, a contest scoreboard is warm under the same contest and epoch tuple, and ordinary contest submissions finish judging without admin rejudge or scoreboard-affecting admin mutations
- **THEN** `contest_rank` epoch is not incremented and concurrent reads across API instances reuse the cached snapshot until `cache_expires_at`, after which distributed locking coalesces recomputation to a single database load observing the new submissions

### Requirement: Admin contest statistics aggregate in-window submission outcomes per contest problem
`GET /api/admin/contests/{id}/statistics` MUST require the existing admin read gate plus `FullManage`, `Collaborator`, or `contest:view:all`. It MUST return existing totals and verdict counts for current contest problems in `display_seq` order, including MLE and other statuses. Each problem MUST retain `submission_count`, `ac_count`, `wa_count`, `tle_count`, `mle_count`, `re_count`, `ce_count`, `other_count`, and `distinct_submitters`.

#### Scenario: Contest staff inspects per-problem submission distribution
- **WHEN** a contest creator or collaborator requests `GET /api/admin/contests/{id}/statistics`
- **THEN** the API returns aggregated in-window verdict breakdowns for each contest problem in `display_seq` order

#### Scenario: Summary and verdict components use one eligible submission set
- **WHEN** submissions occur at both contest boundaries, on current lineup problems and on outside problems, or include in-progress and rejudged rows
- **THEN** only this contest's submissions for current lineup problems that still exist and have `created_at` within the inclusive contest window count
- **AND** eligible submissions are counted by current status in exactly one of AC, WA, TLE, MLE, RE, CE and other, so each stacked sum equals its problem total and the all-problem sum equals the summary total
- **AND** the four totals represent current roster size, distinct eligible submitters, all eligible submissions and AC submissions, and the per-problem pass rate is AC submissions divided by that problem's total with zero for an empty denominator

### Requirement: Private 1-on-1 clarification threads isolate participants and track unread states
Enrolled participants MUST only create threads or post follow-ups during the `running` phase on open threads (`status != 2`), seeing only their own threads (`404 ClarificationNotFound` otherwise). Contest staff (`FullManage` or `Collaborator`) MAY view all threads, reply (`status = 1`, `last_replied_by`, `user_unread_count + 1`), and update status (`0..=2`). Thread detail reads MUST clear `user_unread_count` for the owner and `admin_unread_count` for staff.

#### Scenario: Participant asks a question and staff reply updates unread counters
- **WHEN** an enrolled participant creates a clarification during a running contest and a collaborator replies
- **THEN** creation sets `admin_unread_count = 1`, staff inspection resets `admin_unread_count = 0`, staff reply sets `status = 1` and increments `user_unread_count = 1`, and participant inspection resets `user_unread_count = 0`

#### Scenario: Participant follow-up after contest end or on closed thread is rejected
- **WHEN** a participant posts a message after `end_time` or when `status == 2`
- **THEN** the API rejects the request with HTTP 403 `ErrorCode::ContestEnded` or HTTP 400 `ErrorCode::BadRequest`

### Requirement: Classic contest scoreboard displays username, nickname, and server-anchored refresh countdown
The Classic contest ranking view MUST render a full-width scrollable table (freezing visible summary columns above scrolled problem columns at `>= 768px` and unfreezing below `768px`), hide `用户名` by default behind a `显示用户名` toggle, enable `自动刷新` by default while hiding manual `刷新`, keep a fixed-width countdown/ready status pill, support `总时间` in minutes or `HH:MM`, render full-bleed verdict cell backgrounds without vertical gaps, and allow mouse drag-to-scroll across the problem columns.

#### Scenario: Classic ranking view gates manual refresh until cache expiry and tolerates missing timestamps
- **WHEN** `RankingComponent.vue` loads a rank response with `cache_expires_at` 4 seconds after `server_time` and the user turns `自动刷新` off
- **THEN** the manual `刷新` button becomes visible, stays disabled showing `"数据更新倒计时: 4秒"` counting down once per second, and transitions to enabled with `"可获取最新数据"` upon reaching `0` while keeping constant pill width so adjacent toolbar controls do not shift
- **AND** when `cache_expires_at` or `server_time` is missing or unparseable, the view shows `"可获取最新数据"`, schedules zero timers, and enables manual refresh with no `NaN` text

#### Scenario: Opt-in auto-refresh reloads once after a positive countdown expires and resets on contest switch
- **WHEN** `RankingComponent.vue` loads a scoreboard with a positive server-anchored cooldown
- **THEN** `自动刷新` defaults to on, hides the manual `刷新` button, automatically triggers one scoreboard reload upon reaching `0`, and resumes with one reload if re-enabled after a positive countdown expired while off
- **AND** switching `contestId` cancels previous timers and keeps `自动刷新` on without letting an old contest timer trigger a request for the new contest
- **AND** when `cache_expires_at` is missing, invalid, or already at or before `server_time`, auto-refresh does NOT trigger an immediate reload loop

#### Scenario: Username column is hidden by default and toggled on demand
- **WHEN** `RankingComponent.vue` loads a contest scoreboard
- **THEN** the `显示用户名` toggle defaults to off and the table displays `['排名', '姓名', '总时间', 'AC']` without `用户名`
- **AND** toggling `显示用户名` on displays `用户名` between `排名` and `姓名` with aligned frozen columns on desktop

#### Scenario: Total penalty time switches between minutes and HH:MM
- **WHEN** a user switches the `总时间` display format between `分` (default) and `时:分`
- **THEN** both the table `总时间` column and the personal summary strip update cleanly between raw minutes and `HH:MM` while keeping the `last_ac_at` hover tooltip

#### Scenario: Problem columns area supports mouse drag-to-scroll without breaking clicks or bleeding over frozen columns
- **WHEN** a user presses and drags horizontally inside the right-hand problem columns area beyond the drag threshold
- **THEN** the table scrolls horizontally by the drag delta and suppresses accidental link navigation on mouse release
- **AND** frozen summary columns remain layered above scrolled problem cells with opaque backgrounds so scrolled cell text (such as `1 try`) never paints over `姓名`
- **AND** verdict cell backgrounds (First Blood, AC, WA) fill the full `<td>` height with zero top/bottom gaps even when sibling cells in the same row are taller
- **AND** normal clicks navigate normally and summary columns keep standard text selection

#### Scenario: Scored-attempt counts, search, filter, problem headers, and locate-me preserve original ranks
- **WHEN** a problem has four participants on the scoreboard—zero submissions, CE-only (`is_solved=false, wrong_tries=0`), two WAs (`wrong_tries=2`), and one AC (`is_solved=true`)—and the user searches or selects `仅看有计分记录` (`is_solved || wrong_tries > 0`)
- **THEN** the problem header links to `ContestProblem`, exposes `problem.title` and scored-attempt scope on hover, and displays `1 / 2` (`AC / 计分尝试人数`, deduplicated per participant across the full scoreboard)
- **AND** `仅看有计分记录` filters to the 2 scored participants (WA + AC) while preserving original 1-based full-scoreboard ranks, leaving header counts and full-scoreboard Excel exports unchanged, and resetting pagination to page 1
- **AND** clicking `定位到我` clears active search/filter if needed, navigates to the current user's page, and highlights and scrolls to their row

#### Scenario: Responsive frozen columns preserve narrow-screen access to all problem columns
- **WHEN** the scoreboard renders inside `homeworkDetail.vue` on desktop (`>= 768px`) versus a narrow mobile viewport (`375px`) with long nicknames and multiple problems in light or dark mode
- **THEN** `homeworkDetail.vue` preserves standard container padding (`p-6 my-3`)
- **AND** desktop freezes the visible summary columns with bounded widths, higher `z-index`, and opaque theme backgrounds so scrolled problem cells never bleed through
- **AND** narrow viewports unfreeze summary columns so horizontal scrolling allows viewing and clicking both the first and last problem columns without occlusion

#### Scenario: Error and empty states render clear recovery guidance
- **WHEN** loading the scoreboard fails initially or returns zero matching rows
- **THEN** initial load failure renders an error message alongside a retry button
- **AND** an empty scoreboard renders a styled empty state while an empty search/filter result offers a one-click filter reset

### Requirement: Classic contest scoreboard provides admin-only solved, unsolved, and full Excel export actions
When `canManage` is true, `RankingComponent.vue` MUST render `导出已做名单`, `导出未做名单`, and `导出全部名单` buttons in the top-right header, exporting from the full current scoreboard rows (all pages, keeping hidden admins excluded) while preserving original 1-based scoreboard ranks before filtering (`solved_count > 0`, `solved_count === 0`, or all), reusing `sequenceLabel` for problem columns, and omitting `"null"` text. Non-managers MUST NOT see these buttons.

#### Scenario: Contest manager exports solved, unsolved, and full scoreboard workbooks preserving original ranks
- **WHEN** a manager views a multi-page contest scoreboard with solved (`solved_count > 0`) and unsolved (`solved_count === 0`) rows and triggers solved, unsolved, and full Excel exports
- **THEN** each export covers all scoreboard pages (never re-introducing hidden admins), preserves original scoreboard ranks (so the first unsolved row keeps its original rank), formats unsolved cells without `"null"`, produces a header-only sheet when empty, and hides export buttons from non-managers

### Requirement: Classic contest statistics identifies all verdicts in the per-problem chart
The statistics page MUST show stacked AC, WA, TLE, MLE, RE, CE and other counts per problem, with the contest problem label, per-verdict counts and total identifiable from the tooltip and a text-accessible equivalent.

#### Scenario: Staff inspects a bar with nonzero MLE and other
- **WHEN** the response contains a problem with MLE and other submissions
- **THEN** both appear as distinguishable segments, the tooltip identifies the problem and all counts including zeros and the total, and the values can also be read without pointer hover

### Requirement: Admin contest submission trends use bounded contest-relative buckets
The admin statistics response MUST provide a trend using the same eligible submissions as the totals and count by submission creation time. The trend MUST span the complete scheduled contest using at most 20 consecutive contest-relative buckets, UTC boundaries, explicit zero counts for empty buckets, and an inclusive final end.

#### Scenario: Trend partitions the contest window and reconciles with totals
- **WHEN** a valid schedule has submissions exactly at start, at an internal bucket boundary, at end and outside the schedule
- **THEN** the start belongs to the first bucket, the internal boundary to the later bucket, the end to the last bucket, and outside rows are excluded
- **AND** for normal durations the chart shows all 20 relative steps from 5% through 100%, with zero-count buckets filled, and the sum of bucket counts equals total submissions in the same response

#### Scenario: A long contest or a contest with no submissions produces a bounded chart
- **WHEN** the contest lasts many days, is still running, or has no eligible submissions
- **THEN** the chart keeps the same relative bucket policy and displays each interval's UTC bounds and count, including zero for empty future intervals within the schedule
- **AND** a nonpositive historical window or a server without a trend field yields a distinct unavailable state

### Requirement: Contest managers can inspect a paginated student performance table
The admin statistics page MUST provide a paginated student table only to that contest's FullManage or Collaborator actors who pass the existing admin read gate. Each row identifies one current roster member or eligible submitter and reports the count of distinct lineup problems with AC, the completion rate and eligible attempt count. The read-only table MUST use a deterministic order.

#### Scenario: Roster and eligible submitter sets contribute different rows
- **WHEN** an authorized manager reads an administered contest with an enrolled user who has not submitted, an in-window submitter outside the current roster, and duplicate AC or attempts after AC
- **THEN** both users appear once, zero-activity roster members have zeros, distinct solved counts are per problem, all eligible attempts count, and completion uses the current existing lineup size with 0% when it is empty
- **AND** rows are ordered by solved count descending and user ID ascending across pages, displaying user ID, username and nickname with a neutral missing-account fallback

#### Scenario: Student identities remain restricted while aggregate statistics remain accessible
- **WHEN** a read-only `contest:view:all` viewer, ordinary participant, unrelated staff member or anonymous caller requests student details
- **THEN** the server denies student detail access to callers without that contest's FullManage or Collaborator role under the admin read gate
- **AND** an authorized aggregate-only viewer still sees charts and totals. The student response uses private, no-store caching, and its identity projection contains only user ID, username and nickname. The aggregate and public responses carry no student rows

#### Scenario: Student rows differ from the formal scoreboard
- **WHEN** an authorized manager opens student details for a contest configured to hide admins in rank
- **THEN** statistics includes qualifying managers and other users by the same roster and eligible submission rules, and the formal rank and its Excel exports keep their existing exclusion behavior

### Requirement: Classic contest administration shows aggregate statistics and unread staff clarifications
The classic contest administration interface MUST use the existing authorized aggregate statistics and clarification list responses. Staff clarification badges MUST use the staff unread count for the selected contest.

#### Scenario: Problem editors use existing contest management reads
- **WHEN** a problem editor with the baseline contest grants opens another author's contest administration page
- **THEN** the existing contest management permission authorizes viewing aggregate statistics and staff clarification threads
- **AND** any nonzero staff unread badge reflects `admin_unread_count` from the selected contest's authorized clarification data and reflects the updated count after reading a thread

### Requirement: Clarification responses include optional author avatars

Clarification thread DTOs MUST expose the author's nullable `avatar_url`. Clarification message DTOs MUST expose the sender's nullable `sender_avatar_url`.

#### Scenario: Participants and staff see the authors' current avatars

- **WHEN** an authorized actor lists, creates, or reads clarification threads or replies to a thread
- **THEN** every returned thread and message includes the corresponding avatar URL or null when the account has no avatar

### Requirement: Clarification image uploads require contest access

`POST /api/contests/{id}/clarifications/images` MUST require authentication and apply the contest visibility rule. Full managers and collaborators MAY upload in any phase. Other users MUST be enrolled and the contest MUST be running. The server MUST recheck access inside the contest transaction.

#### Scenario: Eligible contest users upload an image

- **WHEN** a full manager or collaborator with contest access, or an enrolled participant in a running contest, submits a valid multipart image
- **THEN** the API validates the image using the existing contest upload rules, returns HTTP 201 with the existing contest image response, and the image URL uses `/api/uploads/contest/<uuid>.<extension>`

#### Scenario: The request is ineligible or supplies an invalid image

- **WHEN** an unenrolled non-manager requests an upload, an enrolled non-manager attempts an upload outside the running phase, or an eligible caller uploads invalid or spoofed image data
- **THEN** the API returns HTTP 403 for the enrollment or phase failure or HTTP 400 for the invalid image, and leaves no file for the rejected request

#### Scenario: Access is revoked during upload

- **WHEN** an initially eligible actor fails the authorization recheck or its transaction fails after the file is stored
- **THEN** the API rejects the request and removes the stored file

### Requirement: Contest clarifications render local KaTeX math without weakening untrusted Markdown sanitization
Contest clarification messages and compose/reply previews MUST render inline `$...$` and display `$$...$$` LaTeX math (including KaTeX geometric `<svg>`/`<path>`/`<line>` glyphs such as `\begin{cases}` and `\sqrt{x}`) locally via the shared hardened KaTeX pipeline, faithfully fall back any non-geometric/disallowed tag to escaped original source, and preserve strict zero-SVG/zero-`style` sanitization on outer untrusted participant Markdown.

#### Scenario: Participant clarification safely renders math, falls back SVG formulas, and blocks XSS and layout DoS
- **WHEN** a participant or staff clarification message includes inline/block math (including `\begin{cases}` and `$\sqrt{x}$`), a valid contest or staged draft image, raw `<svg onload="alert(1)">`, raw HTML with inline styles, and malicious LaTeX directives (`\href{javascript:alert(1)}{click}`, `\rule{999999em}{999999em}`)
- **THEN** valid KaTeX formulas render with strictly validated geometric `<svg>`/`<path>`/`<line>` glyphs (degrading any disallowed/non-geometric tag cleanly to escaped original text with delimiters), approved contest/draft images remain intact, raw user `<svg>` and HTML are escaped without injecting outer `<svg>` or `style`, and malicious LaTeX directives are neutralized

### Requirement: Classic contest pages surface persistent bottom-right alerts and unread badges for new announcements and clarification activity
Across Classic contest shell and contest problem pages, eligible authenticated users MUST receive persistent closable `bottom-right` alerts with navigation actions and unread tab badges for unseen announcements (including managers) and unread clarifications (admin replies for participants; contestant messages for managers), using visibility-aware polling deduplicated by user and contest.

#### Scenario: All eligible users including managers receive persistent bottom-right alerts and unread badges for new announcements
- **WHEN** an authenticated participant or contest manager/collaborator with open contest content is on any non-announcement contest tab or on the contest problem detail page (`/contests/:contestId/problems/:seq`) and one or more announcement IDs not yet recorded as read or alerted for that `(userId, contestId)` appear
- **THEN** the「公告」navigation tab in the contest shell displays the unread announcement count badge, and a single persistent closable `bottom-right` alert displays the latest unseen announcement summary with a「查看公告」button
- **AND** clicking「查看公告」dismisses that alert and navigates to the contest announcements page, whereas closing the alert manually keeps the「公告」tab unread badge visible and suppresses repeated popups for those same IDs until an even newer announcement ID arrives
- **AND** viewing the announcements page while visible (including after an admin publishes an announcement on that page) marks loaded announcement IDs as read and alerted, clears the「公告」tab badge, dismisses any active announcement alert without self-popping, never alerts for edits to an already-seen announcement ID, and discards any older in-flight background announcement snapshot so it cannot resurrect cleared badges or alerts

#### Scenario: Participants receive persistent alerts and unread badges on admin clarification replies and managers receive them on contestant questions
- **WHEN** an enrolled participant's own clarification thread has `user_unread_count > 0` after an administrator reply, or a contest manager/collaborator has contestant threads with `admin_unread_count > 0`, while not actively viewing that specific thread in a visible tab
- **THEN** the「答疑」navigation tab displays the role-appropriate unread count badge (`user_unread_count` sum for participants; `admin_unread_count` sum for managers) and a single persistent closable `bottom-right` alert displays the unread summary with a「查看答疑」button targeting the thread directly when only one thread is unread or the clarifications list when multiple threads are unread
- **AND** polling the same unchanged unread watermark does not emit duplicate alerts, whereas a newer reply or additional unread count replaces the alert or raises a fresh alert if previously dismissed
- **AND** opening a thread reliably signals read activity on first successful detail load or newly consumed unread messages—even when detail settles before the thread list or active list filters omit that thread—immediately refreshing and clearing or retargeting the「答疑」badge and alert without waiting 30s, without adding redundant full-list fetches on idle 10s detail polls, and without letting an earlier pre-read list response overwrite post-read state

#### Scenario: Unenrolled visitors and upcoming non-staff users do not trigger unauthorized clarification or announcement polls
- **WHEN** an authenticated non-staff user views an `upcoming` contest overview, or an unenrolled authenticated visitor views an `ended` `public` contest
- **THEN** the upcoming non-staff user sends neither announcement nor clarification alert polls until content opens
- **AND** the unenrolled `ended` `public` visitor polls announcements only and sends zero `GET /api/contests/{id}/clarifications` requests

#### Scenario: Hidden contest tabs pause read-side-effect polling and suppress alert claims while foreground return coordinates refresh
- **WHEN** a tab showing contest announcements, clarification list, clarification detail, or background contest alerts becomes hidden (`document.visibilityState === 'hidden'`), new replies or announcements arrive while hidden, and the tab later returns to visible
- **THEN** periodic timers for contest alerts (30s), announcements (15s), clarification list (15s), and clarification detail (10s) pause while hidden so a hidden clarification detail tab sends zero new read-side-effect detail `GET` requests (preventing it from clearing unread counts before another visible tab polls), and a hidden announcements tab does not mark unseen announcements as read
- **AND** any alert poll response settling while hidden writes neither read/alerted watermarks nor toasts, returning to visible coordinates refresh promptly (respecting the foreground rapid-flicker cooldown), background transient network/5xx errors stay silent and retry on the next cycle, and 401/403/404 responses stop background polling for that resource

#### Scenario: Cross-tab serialization and shared freshness prevent out-of-order regressions, duplicate alerts, and lost writes across tabs
- **WHEN** two different accounts share a browser, two visible tabs of the same `(userId, contestId)` concurrently settle identical or out-of-order clarification responses (stale `W1` settling after `W2`, stale zero-unread settling after `W2`, or stale unread settling after another tab confirmed reading the thread—even before `storage` events arrive), concurrently update announcement read state and clarification watermarks, perform equal-count replacement (reading thread A while thread B becomes unread), or navigate within vs. away from the contest or log out
- **THEN** storage keys are isolated per `(userId, contestId)`; when same-origin Web Locks (`navigator.locks`) are available, concurrent read-modify-write claims are serialized with field-preserving merges and a shared per-`(userId, contestId)` clarification revision verified inside the lock (advanced on confirmed reads and watermark changes, never on unchanged steady-state polls) so simultaneous tabs emit at most one alert, delayed stale responses never regress, erase, or resurrect watermarks/badges/alerts and instead discard and converge via coalesced refresh, subsequent identical watermarks do not re-alert while genuinely newer replies still alert, and concurrent announcement/clarification writes are both preserved (degrading to in-tab serialization and best-effort cross-tab deduplication when Web Locks are unavailable, and in-tab in-memory fallback when `localStorage` is unavailable or corrupted)
- **AND** cross-tab `storage` diffing compares clarification entries by exact thread key, watermark value, and shared revision (not total count), immediately clearing or retargeting an open stale alert on equal-count replacement
- **AND** active bottom-right contest alerts remain visible across in-contest navigation (`homeworkDetail.vue` ↔ `ContestProblemPage.vue`) and are immediately removed along with timers and stale in-flight responses upon leaving the contest, switching contests, or logging out

### Requirement: Authorized contest managers can export in-window contest submissions as an audited ZIP archive
`GET /api/admin/contests/{id}/submissions/export` MUST enforce authentication, `ContestAdminRead`, live principal checks, `StaffManage`, and `submission:view:all` before validating `scope` (`ac`|`all`). It MUST enforce process-wide concurrency (`429`) and pre-fetch bounds (`<=10000` rows, `<=32 MiB` code), stream a `private, no-store` ZIP with formula-safe UTF-8 BOM `submissions.csv` and bit-exact `codes/...` files, and commit an `EXPORT` `operation_log` row before HTTP 200.

#### Scenario: Contest manager with admin read access and submission:view:all exports AC-only and all in-window submissions as ZIP
- **WHEN** a `FullManage` manager (`contest:update:all`, or contest creator holding `contest:update`) or a contest collaborator who holds BOTH `ContestAdminRead` (`contest:create`, `contest:update*`, or `contest:view:all`) and `submission:view:all` (or `sysadmin`) requests `GET /api/admin/contests/{id}/submissions/export?scope=ac` and `?scope=all` for a contest containing in-window AC, WA, TLE, and CE submissions (including staff submissions, inclusive `start_time`/`end_time` boundary rows, out-of-window submissions, and submissions for a problem removed from the lineup)
- **THEN** `scope=ac` returns HTTP 200 (`Content-Type: application/zip`, `Content-Disposition: attachment; filename="contest_{id}_ac_submissions.zip"`, `Cache-Control: private, no-store`, `X-Content-Type-Options: nosniff`) containing only in-window current-lineup AC submissions (including staff AC submissions) and `scope=all` returns all in-window current-lineup submissions regardless of verdict, both excluding out-of-window and non-lineup rows
- **AND** `submissions.csv` starts with UTF-8 BOM, uses CRLF RFC 4180 quoting with exact 12-column header order `提交编号,题目ID,比赛内题目编号,题目名,提交作者ID,提交作者用户名,提交作者昵称,编程语言,判题情况,提交时间,代码文件,提交代码`, sorts rows deterministically by `(display_seq ASC, created_at ASC, submit_id ASC)`, formats `提交时间` as RFC 3339 UTC, maps `判题情况` to short labels (`AC`, `WA`, `TLE`, `MLE`, `RE`, `CE`, `PE`, `SE`, `Pending`, `Compiling`, `Judging`, `Cancelled`, `Failed`), applies spreadsheet formula-injection neutralization (prefixing `'` when raw or leading-whitespace-trimmed text starts with `=`, `+`, `-`, `@`, `\t`, `\r`) to user/admin-controlled text cells (`题目名`, `提交作者用户名`, `提交作者昵称`, `编程语言`, `提交代码`), and links each row's `代码文件` column to its exact entry path in the ZIP
- **AND** each `codes/<problem_seq>_<problem_id>/<author_dir>/<submit_id>_<verdict>.<ext>` entry uses validated relative POSIX archive paths (zero path-traversal or Windows-reserved-name hazards), maps the language extension from `language_name`, stores the exact unmodified UTF-8 `submission.code` bytes, and each successful export commits a corresponding `operation_log` (`op_type = "EXPORT"`, `target_type = "contest"`, `target_id = id`) row

#### Scenario: Empty contest or zero AC submissions produces a valid header-only ZIP
- **WHEN** an authorized manager exports `scope=ac` on a contest with zero in-window AC submissions
- **THEN** the API returns HTTP 200 with a valid ZIP containing only `submissions.csv` (UTF-8 BOM + header row) and zero entries under `codes/`, and commits an `operation_log` row with `submission_count = 0`

#### Scenario: Unauthorized, read-only viewer, or incomplete-permission collaborator/creator is denied before parameter validation
- **WHEN** an unauthenticated caller, an ordinary participant, a contest collaborator holding ONLY `submission:view:all` without `ContestAdminRead`, a contest creator lacking `contest:update`/`contest:update:all` (and not a collaborator), a read-only `contest:view:all` viewer holding `submission:view:all`, an unrelated teacher, or a contest collaborator with `ContestAdminRead` lacking `submission:view:all` requests `GET /api/admin/contests/{id}/submissions/export` (even with an invalid `scope`)
- **THEN** the API rejects unauthenticated callers with HTTP 401 `AUTH_UNAUTHORIZED`, rejects callers failing `ContestAdminRead` or lacking `submission:view:all` with HTTP 403 `PERM_FORBIDDEN`, rejects callers lacking `StaffManage` on that contest with HTTP 403 `PERM_RESOURCE_OWNERSHIP_REQUIRED`, returns HTTP 404 `CONTEST_NOT_FOUND` for missing contests, and writes zero `operation_log` rows

#### Scenario: Invalid scope, oversized exports, concurrency saturation, cancellation, or audit failure fail safely
- **WHEN** an authorized manager omits `scope` or supplies an unsupported `scope` or unknown query field, OR the matching set exceeds `10000` rows or `32 MiB` raw source bytes (while exact `10000` rows and exact `32 MiB` are permitted), OR all process-wide export permits (`2`) are currently held by active or timed-out/cancelled in-flight compression/streaming tasks, OR writing `operation_log` fails
- **THEN** invalid query parameters return HTTP 400 `BAD_REQUEST`, oversized exports return HTTP 400 `VALIDATION_FAILED` before acquiring a permit or loading full source code, concurrency saturation immediately returns HTTP 429 `RATE_LIMIT_EXCEEDED` without queuing a DB connection, loading source code, building a ZIP, or writing a successful `operation_log` row, cancelling or timing out a request mid-compression does not release its permit until the blocking task finishes (and recovers cleanly once finished or failed), and audit persistence failure fails the request without returning the archive

### Requirement: Classic contest submissions and admin contest statistics pages provide dual-scope ZIP export actions
Both `StatusIndex.vue` (inside `homeworkDetail.vue`) and `ContestStatistics.vue` MUST render `导出所有 AC 提交` and `导出全部提交` buttons only when the user satisfies `ContestAdminRead`, per-contest `can_manage`, and `submission:view:all` (honoring `sysadmin`), downloading the ZIP with in-flight locking, contest-switch/unmount cancellation, and clean 4xx/429/5xx error handling.

#### Scenario: Authorized contest manager exports from both contest submissions tab and admin statistics page
- **WHEN** an eligible user (`ContestAdminRead` ∧ `can_manage` ∧ `submission:view:all`, or `sysadmin` with `can_manage`) opens `/contests/:contestId/submissions` or `/admin/contests/:contestId/statistics` and clicks `导出所有 AC 提交` or `导出全部提交`
- **THEN** both export buttons disable while the request is in flight, a single `cache: 'no-store'` request hits `GET /api/admin/contests/{id}/submissions/export?scope=ac` or `scope=all`, the returned ZIP blob downloads under a sanitized filename (`比赛提交_<标题>_仅AC.zip` / `比赛提交_<标题>_全部.zip`) and revokes its object URL, and switching contests or unmounting mid-request aborts the request without triggering a stray download or toast
- **AND** backend 4xx/429 JSON errors (such as export limit exceeded or concurrent export saturation) display the server's Chinese error message without leaking 5xx internals
- **AND** the ordinary global `/submissions` page, non-managers, read-only `contest:view:all` viewers with `submission:view:all`, collaborators with `submission:view:all` ONLY (lacking `ContestAdminRead`), and collaborators with `ContestAdminRead` lacking `submission:view:all` never render the export buttons
