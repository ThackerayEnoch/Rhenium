# Rhenium

The Rhenium Online Judge platform domain language, starting with identity, access control, user profile, ranking, and security audit.

## Identity & Account

**User**:
A registered or administrator-provisioned person identified by a unique lowercase username. A **User** is never deleted; access is revoked by disabling the account or setting an expiration timestamp.
_Avoid_: Member, student account, user_info

**Password Initialization**:
The state indicating whether a **User** has replaced an administrator-supplied initial or reset password with their own password.
_Avoid_: `is_logged_in`, first login flag

**Registration Policy**:
The dynamic site-wide policy governing whether self-registration is open and whether a student number is mandatory during registration.
_Avoid_: Auth switch, signup config

**Public Profile**:
The strictly sanitized public view of a **User** (display identity, public biography fields, role badges, and **Global Ranking** statistics) containing no private contact, student number, or administrative status fields.
_Avoid_: User detail, `UserInfoVO`

**Global Ranking**:
The site-wide leaderboard ordering **Users** by distinct solved problems descending, total submissions ascending, and earliest last-solved timestamp ascending.
_Avoid_: Rating, CF rating, `user_record`

## Session & Security

**Session**:
A server-tracked authenticated login grant bound to one **User** at a time (single-login eviction) and delivered to browsers exclusively via an `HttpOnly` cookie, carrying the login IP and login timestamp for audit visibility.
_Avoid_: JWT, stateless token

**Login Guard**:
The pre-authentication rate and failure-lockout control that throttles excessive login attempts per client IP and temporarily locks repeated password failures per username.
_Avoid_: Captcha, slider verification

**IP Login Strategy**:
A per-**User** login access policy restricting allowed client network scope (private, public, or all) and per-IP-family mode (allow all, deny all, or **IP Whitelist Entry** matching), evaluated live against its expiration timestamp.
_Avoid_: IP filter, firewall rule

**IP Whitelist Entry**:
A canonical IPv4 or IPv6 CIDR block (with zero host bits) permitted for a **User** whose **IP Login Strategy** is in whitelist mode.
_Avoid_: Raw IP string

**Login Audit**:
An append-only record of every login attempt (succeeded, failed credentials, or blocked by **IP Login Strategy**) capturing client IP, user agent, outcome, and failure reason.
_Avoid_: Access log

**Operation Audit**:
An append-only administrative record capturing who performed a privileged write action, the target entity, summary, structured details, and client IP.
_Avoid_: System error log

## Access Control (RBAC)

**Role**:
A named authority group assigned to one or more **Users**; a **User** may hold multiple **Roles** simultaneously.
_Avoid_: Group, class

**System Role**:
One of the six built-in **Roles** (`sysadmin`, `admin`, `problem_editor`, `teacher`, `collaborator`, `user`) whose codes cannot be renamed or deleted.
_Avoid_: Built-in group

**Permission**:
A flat `module:action[:scope]` API authorization code bound to **Roles**; code-defined **Permissions** are immutable in code and never include UI menu trees.
_Avoid_: Menu permission, route tree

## Site Content, Issues & Media

**Site Notice**:
A platform-wide announcement authored by an administrator, ordered by pinned state, pin priority, and creation time, with visibility toggling between public display and hidden draft.
_Avoid_: Broadcast, news item

**Issue**:
A feedback ticket submitted by a **User** with a title, description, workflow status (`0..=4`), priority (`0..=2`), public/private visibility, optional existing tags, and threaded **Issue Comments**.
_Avoid_: Bug report only, support mail

**Issue Comment**:
A chronological reply posted by a **User** or administrator on an **Issue**.
_Avoid_: Ticket note

**System Configuration**:
A keyed dynamic platform setting stored as structured JSON (`site.basic`, `auth.policy`, `home.banners`) with a public-read flag controlling whether anonymous visitors may fetch it.
_Avoid_: Env variable, static TOML config

**Media Upload**:
A validated image file (avatar, site asset, issue attachment, problem statement asset, or contest description asset) stored on local disk under a categorized upload directory with a random UUID filename and served with path-traversal protection and `nosniff` headers.
_Avoid_: Blob column, raw file path

## Problem & Judge Catalog

**Problem**:
An algorithmic task identified by an internal ID and an optional unique display code, containing its statement, I/O format, sample pairs, resource limits, **Judge Mode**, allowed **Languages**, and **Tags**. A **Problem** is never deleted; visibility is retracted by switching its **Problem Visibility** to hidden.
_Avoid_: Question, exercise, `problem_info`

**Problem Visibility**:
The access state of a **Problem**: `1` (publicly visible in the catalog) or `2` (hidden draft or contest-reserved problem, returning `403 ProblemHidden` to callers lacking `problem:view:all`).
_Avoid_: Soft delete flag, `is_deleted`

**Judge Mode**:
The evaluation strategy of a **Problem**: `default` (standard text comparison), `spj` (Special Judge checker), or `interactive` (interactive interactor); `spj` and `interactive` require non-empty checker source code paired with an enabled SPJ-capable **Language**.
_Avoid_: Checker type, judge flag

**Judge Case Mode**:
The per-**Problem** testcase execution policy: `fail_fast` (default; stop immediately on the first non-`Accepted` **Testcase**) or `all_cases` (evaluate all enabled **Testcases** with bounded sub-concurrency and aggregate the final verdict deterministically).
_Avoid_: OI mode, partial scoring mode

**Judge Version**:
A monotonically increasing integer on a **Problem** that increments atomically whenever judge-affecting limits, **Judge Mode**/SPJ settings, allowed **Languages**, or **Testcases** change, enabling lock-free downstream cache invalidation without caching testcase bytes in Redis.
_Avoid_: ETag only, cache timestamp

**Testcase**:
An ordered input/output file pair (`*.in` and `*.out`) stored on local disk under a **Problem**'s testcase directory and indexed in PostgreSQL, validated against path traversal and archive bombs on upload and never cached by content in Redis.
_Avoid_: Sample, example, test data blob

**Language**:
A curated, read-only programming language entry defining display metadata, starter code template, SPJ capability, and display order; server-side compile commands are never exposed to API clients.
_Avoid_: Compiler config, remote language

**Tag**:
A reusable classification label (unique name, `#RRGGBB` color, enabled state) bound to **Problems** and **Issues** for filtering and organization.
_Avoid_: Category, topic string

**Active Contest Lock**:
The anti-leak guard that rejects changing a **Problem**'s **Problem Visibility** from hidden (`2`) to public (`1`) while the **Problem** is linked to any visible **Contest** whose end time has not yet passed.
_Avoid_: Contest freeze, problem archive lock

## Contest & Scoreboard

**Contest**:
A time-bounded ACM/ICPC competition with a dynamic **Contest Phase** derived from its start and end timestamps, an **Access Mode**, a curated ordered set of **Contest Problems**, an allowed **Language** whitelist, and a global visibility switch. A **Contest** is never deleted; it is withdrawn from non-administrative view by setting visibility to hidden.
_Avoid_: Homework, exam, `contest_info`

**Contest Phase**:
The live schedule state of a **Contest** relative to current server time: `upcoming` (before start time), `running` (at or after start time and before end time), or `ended` (at or after end time).
_Avoid_: Static status column, `contest_status`

**Access Mode**:
The enrollment policy of a **Contest**: `public` (one-click self-registration while unended, and open read-only review after ending), `protected` (self-registration gated by a contest entry password, remaining participant-only after ending), or `private` (closed to self-registration and visible only to administrator-enrolled participants and contest staff).
_Avoid_: Contest auth integer, group contest

**Contest Collaborator**:
A **User** invited by the **Contest** creator or a global administrator to assist with operational duties on that specific **Contest** (pre-start preview, participant roster management, **Contest Announcements**, **Clarifications**, and statistics) without authority to alter core schedule, access settings, problem lineup, or other collaborators.
_Avoid_: Teaching assistant role, co-owner

**Contest Problem**:
A **Problem** bound to a **Contest** at a zero-based display sequence (`0, 1, 2...` presented as `A, B, C...`) with optional contest-scoped time, memory, and stack limit overrides that supersede the underlying **Problem** defaults within that **Contest**.
_Avoid_: Cloned problem, homework question

**Contest Announcement**:
An official notice published inside a specific **Contest** by its creator, a **Contest Collaborator**, or a global administrator, readable by authorized participants once the **Contest** starts.
_Avoid_: Site notice, system mail

**Clarification**:
A private question-and-answer thread initiated during a `running` **Contest** by a participant (optionally referencing a **Contest Problem**), visible only to that participant and the **Contest**'s administrative staff, with separate unread counters and open/answered/closed workflow states.
_Avoid_: Public forum post, issue ticket

**ACM Scoreboard**:
The real-time contest ranking computed from in-window submissions by ordering participants on solved **Contest Problems** descending, total penalty minutes ascending (elapsed whole minutes to first `Accepted` plus 20 minutes per prior non-`CompileError`/non-`SystemError` rejected attempt on solved problems only), and earliest final `Accepted` timestamp ascending, optionally excluding administrative staff from both rankings and First Blood awards.
_Avoid_: OI score table, frozen board, `contest_record`

## Submission & Judging

**Submission**:
A source-code evaluation record created by an authenticated **User** for a **Problem** (optionally bound to a **Contest**) in an enabled **Language**, storing source text, effective lifecycle **Judge Status**, peak time/memory metrics, per-**Testcase** outcomes, and its **Judge Attempt Version**.
_Avoid_: Judge row, run record, `judge`

**Judge Status**:
The integer-coded evaluation state of a **Submission**, advancing monotonically across intermediate states (`Pending = 5`, `Compiling = 6`, `Judging = 7`) to a terminal verdict (`Accepted = 0`, `WrongAnswer = -1`, `CompileError = -2`, `PresentationError = -3`, `Cancelled = -4`, `TimeLimitExceeded = 1`, `MemoryLimitExceeded = 2`, `RuntimeError = 3`, `SystemError = 4`, `SubmittedFailed = 10`).
_Avoid_: String status, OI score status

**Judge Attempt Version**:
The monotonically increasing `submission.judge_version` counter (initialized to `1` and incremented on every **Rejudge**), carried alongside the **Problem**'s **Judge Version** in internal RabbitMQ messages so compare-and-set updates ignore stale or replayed callbacks.
_Avoid_: Problem version reuse, retry count

**Code Share**:
The effective source-code visibility flag (using the **Contest**'s `code_share` for contest submissions and the **Problem**'s `code_share` for practice submissions) controlling whether non-author callers with access to the **Problem** or **Contest** may view a **Submission**'s source code.
_Avoid_: Per-submission `share` column

**Case Result Visibility**:
The effective `open_case_result` flag (contest setting overriding problem default) controlling whether per-**Testcase** results (`submission_case`) are returned on a **Submission** detail view; when disabled, only callers holding `submission:view:all` may inspect individual case details.
_Avoid_: Public testcase dump

**Rejudge**:
An audited administrative operation (`judge:rejudge`) that resets matching **Submissions** (`submission`, `problem`, `contest`, or `contest_problem` scope) to `Pending`, increments **Judge Attempt Version**, deletes stale `submission_case` rows, idempotently recomputes `problem_statistics`, `user_solved_problem`, and `user_statistics` from the `submission` fact table without subtractive decrements, and re-dispatches tasks to `judge.task`.
_Avoid_: Decrementing counters (`-1`), deleting submissions

**Language Runtime Profile**:
A structured entry in `config/languages.toml` defining source and binary filenames, argv-array compile/run commands, ACM time/memory compensation parameters, and process limits for a supported **Language**.
_Avoid_: Shell template string in database

**Sandbox File Guard**:
An RAII handle tracking remote `go-judge` `/file/{id}` memory-file identifiers (compiled binaries, cached SPJ user outputs, and evicted large-input cache entries) so they are deterministically deleted without host temporary files.
_Avoid_: Host temp directory, Redis testcase cache

**Special Judge (SPJ)**:
A custom checker program executed inside `go-judge` against `in`, `out`, and `ans` files using standard `testlib.h`-compatible exit codes (`0 = Accepted`, `1 = WrongAnswer`, `2 = PresentationError`, `>= 3` or abnormal exit = `SystemError`), compiled on demand via singleflight caching.
_Avoid_: Legacy HOJ exit codes (`100`/`101`/`102`/`103`)

**Interactive Interactor**:
A peer program executed concurrently with the user binary inside a single `go-judge` `/run` request over dual proxy pipes (`pipeMapping`), where an explicit interactor `WrongAnswer` or `PresentationError` verdict takes precedence over subsequent user `SIGPIPE` or wall-clock termination.
_Avoid_: Sequential stdin/stdout replay

## Monitoring & Operations

**System Error Log**:
An append-only operational fault record persisted in `system_error_log` for unexpected `api` HTTP 500 errors and `judger`/MQ infrastructure failures (excluding ordinary business validation errors and normal judge verdicts), correlated by `trace_id` and tracked to resolution via `is_resolved`.
_Avoid_: Business error log, access log, `operation_log`

**Stuck Submission**:
A **Submission** still in an intermediate **Judge Status** (`Pending = 5`, `Compiling = 6`, or `Judging = 7`) whose `submission.updated_at` has exceeded a configurable staleness threshold (default 300 seconds) and whose matching **Judge Attempt Version** has no fresh progress entry in Redis `JudgeStatusCache`.
_Avoid_: Slow submission based on `created_at`, failed submission

**Infrastructure Health Probe**:
A bounded, concurrent read-only diagnostic check performed by `rhenium-monitor` across PostgreSQL, Redis, RabbitMQ topology queues (via AMQP passive declare), local storage directories, configured `rhenium-judger` nodes, and in-process **API Runtime Metrics**, degrading individual components cleanly without failing the overall response.
_Avoid_: `log_db_metrics`, Nacos instance scan, `KEYS *`

**API Runtime Metrics**:
Lock-free in-process atomic counters maintained by `rhenium-api`'s HTTP governance middleware tracking cumulative and rolling 5-minute request volume, HTTP status classes (`2xx`/`4xx`/`5xx`), timeouts, and coarse latency buckets.
_Avoid_: External Prometheus scraper state, per-request DB metrics table
