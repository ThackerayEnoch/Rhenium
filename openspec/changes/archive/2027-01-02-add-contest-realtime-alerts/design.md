# Design: Contest Real-Time Announcement and Clarification Alerts

## Context

See [proposal.md](proposal.md) for motivation and scope.

Current Rhenium state:
- `GET /api/contests/{id}/announcements` is Redis-cached (`get_or_load_versioned`, 900s TTL) with immediate `contest_announcements` cache-epoch invalidation on create, update, and delete. Access follows `ContestPolicy::ContentRead` (managers in all phases; enrolled participants in `running`/`ended`; unenrolled visitors in `ended` `public`).
- `GET /api/contests/{id}/clarifications` is backed by composite PostgreSQL indexes `(contest_id, user_id, last_message_at DESC)` and `(contest_id, status, last_message_at DESC)`, returns lightweight thread metadata (`id`, `title`, `user_id`, `admin_unread_count`, `user_unread_count`, `last_message_at`, `status`) without message bodies, and enforces `require_enrolled` for non-staff (so unenrolled visitors on `ended` `public` contests receive 403 and MUST NOT poll it). Opening a thread (`GET /api/contests/{id}/clarifications/{thread_id}`) atomically clears `user_unread_count` for the owner and `admin_unread_count` for staff (`backend/crates/rhenium-contest/src/clarification/service.rs:200-211`).
- Existing contest page resources (`announcements.ts` 15s, `clarifications.ts` list 15s and detail 10s) use `useContestResource` (`frontend/src/features/contests/resource.ts`), which currently schedules `setTimeout` unconditionally even while `document.visibilityState === 'hidden'`. In addition, `clarifications.ts` currently invokes `options.onActivity?.()` only when `list.data.value` already contains the opened thread with nonzero unread count, which misses direct deep-links where `detail` settles before `list` and filtered views where `list` omits the thread.
- Classic contest UI spans two route components: `homeworkDetail.vue` (7 tabs: `Contest`, `ContestProblems`, `ContestRank`, `ContestSubmissions`, `ContestAnnouncements`, `Clarifications`, `Clarification`) and `ContestProblemPage.vue` (`ContestProblem` at `/contests/:contestId/problems/:seq`). Both already fetch `ContestOverviewDto` via `getContest(id, client)`.
- `App.vue` currently mounts one `<Toast :group="toastGroup" position="top-center" />` (`.rhenium-toast-root`) provided per app instance via `createRheniumApp()` (`rhenium-${++appCount}`).

## Goals / Non-Goals

**Goals:**
- Deliver reliable, race-free contest announcement and clarification real-time alerts across all 8 Classic contest routes using only existing backend APIs.
- Keep bottom-right persistent alerts strictly isolated from `top-center` `useNotify()` and `SessionAlerts` toasts, with at most one announcement card and one clarification card displayed concurrently (single-slot replacement rather than toast stacking).
- Prevent hidden tabs from issuing new read-side-effect clarification detail GETs, stealing cross-tab alert claims, or marking unseen announcements read.
- Guarantee immediate unread badge/toast clearing or retargeting after reading a clarification thread or viewing announcements, with monotonic per-resource invalidation so late responses never resurrect cleared state.
- Serialize concurrent cross-tab storage claims and field merges atomically via same-origin Web Locks with explicit degradation guarantees.

**Non-Goals:**
- No backend API, database, cache, or OpenAPI changes.
- No modifications to `useNotify()` or `SessionAlerts.vue` behavior.
- No re-alerting on edits to existing announcement IDs.
- No client-side rollback of a `GET /api/contests/{id}/clarifications/{thread_id}` request that was already transmitted to the server prior to a tab becoming hidden (server-side unread clearing is already committed once transmitted; visibility pausing prevents any new read-side-effect `GET` from being sent while hidden).

## Decisions

### 1. Per-App Contest Alerts Controller + Dedicated Bottom-Right `<Toast>` Group
- **Choice**: Add a cohesive controller module `frontend/src/features/contests/alerts.ts` instantiated once per `createRheniumApp()` (provided via `contestAlertsKey` and disposed on `app.onUnmount`), paired with a dedicated `<Toast position="bottom-right" :group="contestAlertGroup" />` (`.rhenium-contest-alert-toast`) in `App.vue` where `contestAlertGroup = contestAlertToastGroup(toastGroup)` (e.g. `rhenium-1-contest-alert`).
- **Why**:
  - Navigating between `homeworkDetail.vue` and `ContestProblemPage.vue` unmounts one component and lazy-mounts the other. Owning active toast references and route-leave cleanup in the app-level controller preserves active alerts across in-contest route transitions for the same `contestId` without flickering or losing alerts, while immediately clearing them when leaving contest routes, switching `contestId`, or changing/logging out `auth.state.user?.id`.
  - Isolating the bottom-right `<Toast>` by its own group and calling `toast.remove(trackedMessage)` (never `removeAllGroups()`) guarantees `top-center` `useNotify()` and `SessionAlerts` toasts are never touched or mixed.
  - Standalone component unit tests that mount `homeworkDetail.vue` or `ContestProblemPage.vue` without `createRheniumApp()` automatically fall back to a scope-local controller disposed on `onScopeDispose`, keeping tests isolated and leak-free.
- **Alternative Considered**: Mounting `<Toast position="bottom-right" />` locally inside both `homeworkDetail.vue` and `ContestProblemPage.vue`. Rejected because in-contest navigation between problem list and problem statement would unmount and lose active persistent alerts.

### 2. Eligibility Gates, Tab De-Duplication, and Reliable Clarification Read Signaling
- **Choice**: Reuse `GET /api/contests/{id}/announcements` and `GET /api/contests/{id}/clarifications`, gated on shared `isContestContentOpen(contest)` (exported from `frontend/src/features/contests/contest.ts` and shared by `useContest()` and `useContestProblem()`):
  - **Authenticated gate**: `auth.state.status === 'authenticated' && auth.state.user?.id !== undefined`.
  - **Announcement poll eligibility**: `openContent && !offerJoin` (covers managers/collaborators across `upcoming`/`running`/`ended`, enrolled participants in `running`/`ended`, and public `ended` viewers).
  - **Clarification poll eligibility**: `openContent && !offerJoin && (contest.can_manage || contest.is_registered)` (excludes unenrolled visitors on `ended` `public` contests so zero 403s occur).
  - **Role unread projection**:
    - `contest.can_manage === true`: sum of `admin_unread_count` across `row.contest_id === contestId`.
    - `!contest.can_manage && contest.is_registered`: sum of `user_unread_count` across `row.contest_id === contestId && row.user_id === currentUserId`.
- **Tab coordination & reliable read activity (`Item84方案-独审-02`)**:
  - In `homeworkDetail.vue`, `useContestAlerts` replaces the existing standalone `staffClarifications` poller so clarifications are polled once rather than twice.
  - While `selectedTab === 'notifications'`, `NotificationComponent.vue` pushes visible loaded lists via `alerts.syncAnnouncements(contestId, rows, { viewingPage: true })`; the background poller skips redundant `getAnnouncements` fetches while `viewingAnnouncements` is true and resumes them when leaving the announcements tab.
  - In `frontend/src/features/contests/clarifications.ts`, `detail` tracks `notifiedThreadKey` (scoped to `${contest().id}:${isStaff.value ? 'staff' : 'user'}:${id}`) and `lastDetailSignature` (`${result.messages.length}:${result.messages.at(-1)?.id ?? ''}:${result.thread.last_message_at}`):
    - On the **first successful detail load** for a thread key, OR whenever `list.data.value` had nonzero role-appropriate unread count for that thread, OR whenever `lastDetailSignature` changes on a subsequent poll (a new message arrived and was just marked read by `GET`), `useClarifications` reliably invokes `options.onActivity?.()` regardless of whether `list.data.value` has loaded yet or whether status/problem filters omit that thread.
    - On idle 10s polls of the same open thread where `hadUnread` is false and `lastDetailSignature` is unchanged, `options.onActivity?.()` is NOT called, avoiding redundant full-list refreshes.
  - `homeworkDetail.vue` wires `@activity` from `ClarificationsComponent` to `alerts.notifyClarificationActivity()`, which immediately invalidates any in-flight same-tab clarification list request via `clarificationSeq`, advances the shared `clarificationRevision` inside the storage lock (even when `alertedClarifications` had no prior watermark), and issues a fresh unfiltered `listClarifications` fetch (coalescing rapid bursts) so badges and active toasts clear or retarget immediately without waiting for the 30s timer and without allowing delayed responses from other tabs to resurrect the read thread.
- **Alternative Considered**: Adding a new backend combined polling endpoint (like legacy `/contest/notice-and-conversations`). Rejected per Owner decision `e1633` to avoid Level 3 contract/deployment coupling and legacy 60s stale Redis cache lag.

### 3. Visibility-Aware Resource & Controller Lifecycle (`Item84方案-独审-01`)
- **Choice**:
  - Add an opt-in `options?: { pauseWhenHidden?: boolean; foregroundMinGapMs?: number }` parameter (default `pauseWhenHidden: false` so unrelated callers remain unchanged) to `useContestResource` in `frontend/src/features/contests/resource.ts`, and enable `{ pauseWhenHidden: true, foregroundMinGapMs: 3000 }` for:
    - `useContestAnnouncements` (`announcements.ts`, 15s)
    - `useClarifications` `list` (`clarifications.ts`, 15s)
    - `useClarifications` `detail` (`clarifications.ts`, 10s)
  - When `pauseWhenHidden: true` and `document.visibilityState === 'hidden'`:
    - Clear any pending refresh timer immediately and defer automatic reactive/initial reloads until `visibilitychange` returns to `'visible'`. This guarantees a hidden clarification detail tab sends **zero new** `GET /api/contests/{id}/clarifications/{thread_id}` requests with read side effects, and a hidden announcements tab sends zero new announcement fetches or read marks.
  - When `document.visibilityState` transitions `'hidden'` → `'visible'`:
    - `useContestResource` runs any deferred load immediately, or if `refreshMs` is active and `Date.now() - lastCompletedAt >= foregroundMinGapMs`, triggers an immediate reload (otherwise arms the remaining delay `refreshMs - elapsed`).
    - The alert controller (`alerts.ts`) follows the exact same 30s interval / 3s foreground cooldown rule: on `hidden`, clears its pending timer; on `visible`, polls immediately if `Date.now() - lastPollAt >= 3000` or if a hidden-settling response was skipped, otherwise re-arms the remaining timer. On the announcements tab (`viewingAnnouncements === true`), the controller still skips duplicate `getAnnouncements` while `NotificationComponent`'s foreground reload feeds the freshly visible list into `syncAnnouncements` (and if `NotificationComponent` already has loaded rows when returning visible, marks those visible rows read immediately and refreshes if cooldown elapsed).
  - **Hidden-settling guard**: If a background alert response (`getAnnouncements` or `listClarifications`) was initiated while visible and settles AFTER `document.visibilityState === 'hidden'`, the controller MUST NOT write `readAnnouncementIds`, `alertedAnnouncementIds`, or `alertedClarifications` to `localStorage` and MUST NOT emit/replace a toast; instead it flags `pendingForegroundSync = true` so returning to `'visible'` triggers an immediate foreground reconciliation.
  - **Explicit limitation**: If a clarification `detail` `GET` was already transmitted on the wire before `document.visibilityState` switched to `'hidden'`, the server's unread-clear transaction cannot be undone by discarding the client response; visibility pausing prevents any new read-side-effect `GET` from starting while hidden.

### 4. Per-Resource Monotonic Generation & Atomic Cross-Tab Storage Serialization (`Item84方案-独审-02`, `Item84方案-独审-03`)
- **Choice**:
  - **Outer context guard + per-resource monotonic generations**:
    - Outer `epoch` increments on contest switch, leaving contest routes, user/auth change, or disposal (invalidating all resources).
    - Independent per-resource generations `announcementSeq` and `clarificationSeq` increment whenever a new fetch starts OR whenever an authoritative state change occurs:
      - `syncAnnouncements(contestId, rows, { viewingPage: true })` increments `announcementSeq` BEFORE applying `rows`, so any earlier in-flight background `getAnnouncements` settling later sees `reqSeq !== announcementSeq` and is discarded.
      - `notifyClarificationActivity()` / `refreshClarifications()` increments `clarificationSeq` immediately and starts a fresh unfiltered `listClarifications` request, so any pre-read in-flight `listClarifications` settling later sees `reqSeq !== clarificationSeq` and is discarded without resurrecting badges or toasts.
  - **Storage schema** under key `rhenium:contest-alerts:v1:u${userId}:c${contestId}`:
    ```ts
    interface ContestAlertStorage {
      readAnnouncementIds: number[];
      alertedAnnouncementIds: number[];
      alertedClarifications: Record<string, string>; // threadId -> `${role}:${unreadCount}:${lastMessageAt}`
      clarificationRevision: number; // shared monotonic integer guarding cross-tab out-of-order clarification commits
    }
    ```
  - **Same-origin Web Locks serialization + shared clarification freshness (`clarificationRevision`)**:
    - All storage read-modify-write transitions acquire an exclusive lock via `navigator.locks.request(storageKey, ...)` (injectable lock runner for deterministic concurrency tests, defaulting to `globalThis.navigator?.locks`).
    - Before issuing any `listClarifications` request, the controller captures `startRevision = readStorage(storageKey).clarificationRevision`.
    - Confirmed clarification activity (`notifyClarificationActivity()` after thread detail read, reply, create, or status change) acquires the storage lock and unconditionally increments `fresh.clarificationRevision += 1` (even when `alertedClarifications` originally had no entry for that thread) BEFORE starting its post-activity `listClarifications` fetch (which captures the incremented revision). Reactive refreshes triggered by `storage` events or revision-mismatch retries do **not** increment `clarificationRevision` before fetching, preventing cross-tab ping-pong.
    - Inside the lock callback when committing a response, BEFORE mutating anything:
      1. Re-verify `epoch`, `reqSeq` (for the active resource), `(contestId, userId, canManage)`, and `document.visibilityState !== 'hidden'` (for claim/markRead mutations).
      2. Re-read fresh `ContestAlertStorage` from `localStorage` (with `try/catch` schema validation; missing/invalid `clarificationRevision` defaults to `0`).
      3. **Shared clarification freshness check**: when committing a `listClarifications` response, verify `fresh.clarificationRevision === startRevision`. If mismatched (another tab confirmed a read or mutated `alertedClarifications` while this request was in-flight, even if its `storage` event has not yet been delivered), **discard the stale response completely** without touching local badge, toast, `alertedClarifications`, or `clarificationRevision`, release the lock, and schedule one coalesced fresh `refreshClarifications()` (bounded consecutive stale-retry cap, e.g. 3 per burst, resetting on any clean commit so convergence is guaranteed without an infinite loop).
      4. Apply **field-preserving merges**:
         - Announcement updates union-merge `readAnnouncementIds` / `alertedAnnouncementIds` while preserving freshly read `alertedClarifications` and `clarificationRevision` untouched (pruning only IDs absent from the server list if length exceeds 200, never evicting active server IDs or newer IDs already present in `fresh`).
         - Clarification updates update only `alertedClarifications` (pruning keys whose current server unread count is `0`, merging new/updated watermarks for alertable unread threads) while preserving freshly read `readAnnouncementIds` & `alertedAnnouncementIds` untouched.
      5. **Atomic claim ownership & non-noisy revision bump**:
         - Announcements: `claimed = serverIds.filter(id => !fresh.readAnnouncementIds.includes(id) && !fresh.alertedAnnouncementIds.includes(id))`. Only when `claimed.length > 0` does this tab persist `claimed` into `alertedAnnouncementIds` and gain permission to show/replace a new announcement toast.
         - Clarifications: excluding `activeClarificationThreadId` while visible, `claimed = alertableUnreadThreads.filter(t => fresh.alertedClarifications[String(t.id)] !== watermark(t))`. Only when `nextAlertedClarifications` actually differs from `fresh.alertedClarifications` (new watermark claimed, watermark updated, or unread thread key removed) does this tab increment `clarificationRevision += 1` and write back to `localStorage`; ordinary steady-state polls with unchanged `alertedClarifications` do **not** increment `clarificationRevision` or write `localStorage`, preventing cross-tab refresh loops. Only when `claimed.length > 0` does this tab gain permission to pop a new clarification toast.
      6. Write merged JSON to `localStorage` before releasing the lock.
    - **Toast maintenance vs. new toast creation**:
      - If NO toast is open for that category, only the claiming tab opens one.
      - If a toast IS ALREADY open in this tab for that category: dismiss it immediately when unread drops to `0`; if unread remains `> 0` but the open toast's summary/target no longer matches current unread state (e.g., one of two unread threads was read, or an equal-count replacement swapped thread 11 for thread 12), replace the open toast in-place with the current valid target without ever reopening a toast the user already closed.
  - **Per-key cross-tab `storage` diffing**:
    - Maintain `lastObservedClarificationWatermarks: Record<string, string>` and `lastObservedClarificationRevision: number` per active `(userId, contestId)`.
    - On `window` `storage` event for the active key:
      - Re-read fresh storage and immediately recompute announcement unread count (dismissing the open announcement toast if `0`, or updating it if still open and changed).
      - Trigger a coalesced `refreshClarifications()` (without bumping `clarificationRevision`, when visible) whenever `fresh.clarificationRevision !== lastObservedClarificationRevision` OR any thread key/watermark differs between `fresh.alertedClarifications` and `lastObservedClarificationWatermarks` / currently tracked unread thread IDs (by exact thread key and watermark value, never by entry count, covering equal-count replacement where thread A is cleared while thread B becomes unread).
  - **Documented degradation boundaries**:
    - **Web Locks unavailable** (e.g., insecure non-HTTPS HTTP origin where `navigator.locks` is omitted): serialize writes within the current tab using an in-memory per-key promise mutex and keep fresh `localStorage` read-merge-write. Cross-tab deduplication narrows to best-effort: normal staggered 30s polls still deduplicate via `localStorage`, whereas two visible tabs resolving in the exact same millisecond cannot be mutually excluded without `navigator.locks`.
    - **`localStorage` unavailable or throws (`SecurityError` / `QuotaExceededError`) or corrupted JSON**: safely fall back to an in-memory per-`(userId, contestId)` `Map` (deduplication and read state remain intact within the current tab, without cross-tab persistence).
  - **Background error policy**:
    - Transient network / 5xx errors in background polling are swallowed silently (zero top-center error toast) and retried on the next 30s tick / foreground return.
    - Auth-handled errors (`isAuthHandled`) or HTTP `401`/`403`/`404` stop background polling for that specific resource (announcements or clarifications) within the current `(epoch, contestId, userId)` until contest/auth state reloads.

## Risks / Trade-offs

- **[Risk] Server-side unread clear on an already-in-flight `detail` GET before tab hides** → Mitigation: visibility pausing stops all new `detail` GETs while hidden; this residual wire-in-flight boundary is explicitly documented in Non-Goals and does not leak additional requests while hidden.
- **[Risk] Insecure HTTP origins lacking `navigator.locks`** → Mitigation: in-process promise mutex + fresh read-merge-write still preserve single-tab atomicity and staggered cross-tab deduplication; simultaneous millisecond cross-tab mutual exclusion is explicitly scoped to Web Locks-capable origins (HTTPS / localhost).
- **[Risk] First-load `onActivity` on opening a clarification thread adds one unfiltered `listClarifications` call** → Mitigation: occurs once on initial thread open (or when messages actually change), never on idle 10s polls, ensuring reliable immediate badge/toast clearing regardless of list load order or active filters.
- **[Risk] Direct component unit tests with strict fetch mocks (`ContestManagementPanels.test.ts`, `SessionAlerts.test.ts`)** → Mitigation: require `auth.state.status === 'authenticated'` before alert polling (keeping unauthenticated tests untouched), provide scope-local fallback when `contestAlertsKey` is not injected, and explicitly update `ContestManagementPanels.test.ts` and `SessionAlerts.test.ts` for announcement polling and isolated bottom-right container verification.
- **[Risk] Bottom-right Toast overlapping narrow mobile controls** → Mitigation: constrain `.rhenium-contest-alert-toast` width to `min(24rem, calc(100vw - 2rem))`, offset `bottom: 1.25rem; right: 1.25rem`, cap at 2 cards (1 announcement + 1 clarification), and verify light/dark and desktop/mobile viewports in headless Chrome.
