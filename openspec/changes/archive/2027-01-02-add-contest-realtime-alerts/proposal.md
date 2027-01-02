# Proposal: Contest Real-Time Announcement and Clarification Alerts

## Why

During a live contest, participants and contest staff spend most of their time on problem lists, problem statement pages (`/contests/:contestId/problems/:seq`), scoreboards, and submission views rather than staying on the Announcements or Clarifications tabs. Today Rhenium only polls contest announcements after the user enters the Announcements tab, only polls clarification unread counts for contest managers on the contest shell without raising persistent alerts or showing unread badges/alerts to participants, and keeps existing tab timers (including clarification detail reads with server-side unread-clearing side effects) running even when a tab is hidden. As a result, contestants and staff miss urgent errata announcements, contestants miss administrator replies, managers miss incoming contestant questions, and hidden tabs can silently clear unread state.

## What Changes

- **Level 2 (Frontend-only) feature**: Reuse the existing cached `GET /api/contests/{id}/announcements` and indexed `GET /api/contests/{id}/clarifications` endpoints with zero backend, database, or OpenAPI contract modifications.
- **Dedicated bottom-right persistent contest alert Toast**: Mount one dedicated PrimeVue `<Toast position="bottom-right" />` isolated by a separate toast group in `App.vue` for contest announcements and clarification alerts (Owner decision `e1633`), preserving the single `top-center` `<Toast>` exclusively for ordinary `useNotify()` feedback and session recovery alerts.
- **Unified visibility-aware polling across contest routes and page resources**:
  - Poll eligible contest announcements and clarifications every 30s across all contest shell tabs (`homeworkDetail.vue`) and the contest problem detail page (`ContestProblemPage.vue`), pausing when hidden (`document.visibilityState === 'hidden'`) and refreshing promptly on foreground return.
  - Add an opt-in visibility-pause mode to `useContestResource` and enable it for contest announcements (15s), clarification list (15s), and clarification detail (10s) so hidden tabs never issue new read-side-effect `GET /api/contests/{id}/clarifications/{thread_id}` requests or mark unseen announcements as read while hidden, and alert responses settling after hiding never commit alert claims or pop toasts.
- **All-user announcement alerts (including managers) & bidirectional clarification alerts**:
  - Alert all authenticated users with open contest content (including managers/collaborators across `upcoming`, `running`, and `ended` phases, and enrolled participants/eligible viewers once content is open) whenever newly published announcement IDs appear, showing a persistent closable bottom-right card with「查看公告」and an unread badge on「公告」.
  - Alert enrolled participants when their own clarification threads receive unread administrator replies (`user_unread_count > 0`) and alert contest managers when contestant threads have unread messages (`admin_unread_count > 0`), showing a persistent closable bottom-right card with「查看答疑」(targeting the thread directly when single) and an unread badge on「答疑」for both roles.
  - Emit reliable read-activity notifications from `useClarifications` on first successful thread detail read or newly consumed messages without depending on local/filtered list hits (and without extra full-list fetches on idle 10s polls), paired with per-resource monotonic request generations so pre-read/pre-sync stale responses can never resurrect cleared badges or toasts.
- **Atomic cross-tab deduplication and shared freshness protection**: Serialize `(userId, contestId)`-scoped `localStorage` read-modify-write claims via same-origin Web Locks (`navigator.locks`, with documented best-effort fallback when locks are unavailable and in-memory fallback when storage is unavailable/corrupted), guard cross-tab clarification commits with a shared monotonic `clarificationRevision` so delayed out-of-order responses from another tab can never regress watermarks, erase newer alerts, or resurrect cleared threads, use field-preserving merges and per-thread-key `storage` diffing (handling equal-count thread replacements), preserve active toasts across in-contest navigation (`homeworkDetail.vue` ↔ `ContestProblemPage.vue`), and clean up on contest exit, contest switch, or logout.

### Out of Scope

- No new backend endpoints, Redis cache keys, PostgreSQL migrations, WebSocket/SSE push, or OpenAPI schema updates.
- No browser `Notification` API desktop popups, sound effects, or email notifications.
- No re-alerting when an existing announcement's text is edited without creating a new announcement ID.
- No contest alert polling on non-contest routes (`/problems`, `/submissions/:submissionId`, `/contests` hall, `/admin/*`, or auth pages).

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `classic-global-notifications`: Explicitly authorize one dedicated `bottom-right` PrimeVue `<Toast>` group for persistent contest real-time alerts alongside the existing single `top-center` `<Toast>` for all `useNotify()` operation/API feedback and persistent session recovery alerts, with strict group isolation.
- `contest-rank-and-clarifications`: Add observable requirements for contest-wide real-time announcement and clarification alerts, unread tab badges for both announcements and clarifications (participant and staff), visibility-aware polling across contest shell/problem/announcements/clarifications resources, stale-response protection on read/sync, and atomic user+contest-scoped cross-tab deduplication and cleanup.

## Impact

- **Affected Frontend Modules**:
  - `frontend/src/shared/notify.ts` (derive isolated contest-alert toast group helper)
  - `frontend/src/features/contests/resource.ts` (opt-in `pauseWhenHidden` visibility gating for `useContestResource`, default disabled)
  - `frontend/src/features/contests/contest.ts` (export shared `isContestContentOpen` helper)
  - `frontend/src/features/contests/problem.ts` (expose loaded contest overview and `openContent` to `ContestProblemPage.vue`)
  - `frontend/src/features/contests/announcements.ts` (enable visibility-aware pausing for 15s announcements polling)
  - `frontend/src/features/contests/clarifications.ts` (enable visibility-aware pausing for 15s list and 10s detail polling; emit reliable read-activity signal on first detail read or newly consumed unread messages without depending on local/filtered list rows)
  - `frontend/src/features/contests/alerts.ts` (new cohesive contest alert polling, Web Locks-serialized storage deduplication, per-resource monotonic sequence invalidation, per-key cross-tab `storage` sync, and bottom-right Toast controller module)
  - `frontend/src/app/createApp.ts` & `frontend/src/app/App.vue` (provide per-app contest alerts controller and mount isolated `bottom-right` `<Toast>` with jump action buttons)
  - `frontend/src/themes/classic/pages/contests/homeworkDetail.vue`, `NotificationComponent.vue`, `ContestProblemPage.vue` (bind contest alert sources, display「公告」and「答疑」unread badges, unify clarification polling, and sync visible announcements)
  - Tests: `SessionAlerts.test.ts`, `ContestManagementPanels.test.ts`, and dedicated `ContestAlerts.test.ts`
- **Backend / Contracts / DB**: None (unchanged; zero deployment-order dependency).
- **Acceptance Criteria**:
  1. New announcements alert all eligible users (participants and managers/collaborators) across contest shell tabs and `ContestProblemPage.vue` via a closable bottom-right persistent Toast with「查看公告」and an unread badge on「公告」, without self-popping when actively viewing the visible Announcements page.
  2. Participant clarification replies (`user_unread_count > 0`) and manager unread contestant questions (`admin_unread_count > 0`) both show unread badges on「答疑」and trigger a closable bottom-right persistent Toast with「查看答疑」, re-alerting only on a newer unread watermark, clearing/retargeting immediately upon opening a thread (even when detail settles before list, when list filters omit the thread, or when an older list response returns late), and never letting stale announcement/clarification responses resurrect cleared state.
  3. Visibility pausing covers both the 30s alert controller and contest announcements/clarification list/clarification detail timers so hidden tabs issue zero new read-side-effect detail GETs and never claim alerts or mark announcements read while hidden; returning to visible coordinates refresh cleanly.
  4. Same-origin Web Locks serialize concurrent `(userId, contestId)` storage claims and field-preserving merges across tabs, paired with a shared `clarificationRevision` freshness check inside the lock (emitting at most one alert for simultaneous polls, discarding out-of-order delayed responses before they can regress/erase/resurrect watermarks or badges, converging via coalesced refresh without steady-state ping-pong, and losing zero concurrent updates; documented best-effort degradation when locks are absent and single-tab fallback when storage is unavailable); per-key & revision `storage` diffing handles equal-count thread replacement; active contest toasts survive in-contest navigation (`homeworkDetail.vue` ↔ `ContestProblemPage.vue`), clear immediately on contest exit/switch/logout, and stay strictly isolated from `top-center` `useNotify()` and `SessionAlerts`.
