# Design: Contest Roster Left-Textarea Prefill & Full-Target Diff Sync

## Context

`useAdminContestForm` (`frontend/src/features/admin/contestForm.ts`) already computes server-write diffs on `save()` by comparing `selected = new Set(participantIds.value)` against `original = new Set(participants.value.map((u) => u.user_id))`, calling `addContestParticipants` for `additions` and `removeContestParticipant` for `removals`. However, the UI state model currently treats `participantInput` (left textarea) as a one-way append buffer initialized to `''`, forcing staff to uncheck right-hand cards individually to remove participants.

## Decisions

### 1. Canonical Identifier Parsing & Dirty State Tracking
- Extract shared backend-isomorphic text helpers matching `backend/crates/rhenium-contest/src/shared.rs:338-349` and `participants.rs:25-39`:
  - `parseRosterIdentifiers(input: string): string[]` using the existing separator rule (`input.split(/[\s,，;；]+/).filter(Boolean)`).
  - `isValidContestText(value: string, maxChars: number): boolean`: checks trimmed non-empty, no `\0`, and Unicode scalar length `[...trimmed].length <= maxChars` (matching Rust `trimmed.chars().count()`).
  - `normalizeAsciiUsername(value: string): string | null`: returns `null` if `!isValidContestText(value, 64)`, otherwise trims and folds **strictly ASCII `A-Z` to `a-z`** (`trimmed.replace(/[A-Z]/g, (ch) => String.fromCharCode(ch.charCodeAt(0) + 32))`), never applying Unicode case folding (so U+212A `Kate` stays `\u212Aate` and never matches `kate`, while legacy/short usernames up to 64 chars accepted by `participants.rs` remain supported).
  - `normalizeStudentNo(value: string): string | null`: returns `null` if `!isValidContestText(value, 32)`, otherwise returns `value.trim()` preserving exact case.
- Define `rosterInputSignature(input: string): string` as `JSON.stringify(parseRosterIdentifiers(input))`.
- Track `resolvedInputSignature = ref('[]')` storing `rosterInputSignature(text)` for the last loaded, reset, or committed resolve snapshot, alongside an explicit `rosterRequiresResolve = ref(false)` lock.
- Define `rosterEditable = computed(() => canManage.value && (contestId !== undefined ? rosterLoaded.value : accessMode.value !== 'public'))`.
- Define `rosterDirty = computed(() => rosterEditable.value && (rosterRequiresResolve.value || rosterInputSignature(participantInput.value) !== resolvedInputSignature.value))`.
- Whenever a checkbox toggle occurs while `rosterDirty` is already `true`, set `rosterRequiresResolve = true` so accidentally typing the old text back cannot unlock Save while `participantIds` diverges from that text; only a committed `resolveParticipants()` or `resetParticipants()` clears `rosterRequiresResolve`.
- **Why token-based signature**: Adding harmless trailing whitespace or blank lines does not create a false dirty block, whereas adding, removing, or modifying any identifier (including clearing the box completely) reliably marks `rosterDirty = true`.
- **Untouched edit safety**: On `load()` / `resetParticipants()`, `participantInput` is prefilled with `participants.value.map((user) => user.username).join('\n')` and `resolvedInputSignature` is set to `rosterInputSignature(participantInput.value)`, so `rosterDirty` starts `false`. Editing non-roster fields (such as title or schedule) and clicking Save works immediately without touching participants.

### 2. Race-Safe, Chunked Dual-Column Full-Target Resolution (`resolveParticipants`)
- Replace `useAdminAction` gating (`if (busy.value) return false`) on roster resolution with a dedicated monotonic epoch (`let resolveEpoch = 0`, `resolvingBusy = ref(false)`, `resolvingError = ref('')`, plus `onScopeDispose` invalidation), matching `useAdminQuery.loadLatest()` semantics so newer resolves supersede stale ones instead of being dropped.
- Expose internal `invalidateRosterResolve()` that increments `++resolveEpoch` and clears `resolvingBusy.value = false`. Call `invalidateRosterResolve()` at the start of `load()`, inside `resetParticipants()`, and inside `setParticipantSelected()` whenever the resolution context changes.
- When `resolveParticipants()` starts:
  - Return immediately if `!rosterEditable.value`.
  - Synchronously capture:
    - `const requestEpoch = ++resolveEpoch`
    - `const capturedTokens = parseRosterIdentifiers(participantInput.value)`
    - `const capturedSignature = JSON.stringify(capturedTokens)`
    - `const uniqueTokens = [...new Set(capturedTokens)]`
  - **Empty textarea case (`uniqueTokens.length === 0`)**:
    - Do NOT call `resolveContestUsers`.
    - Atomically set `participantIds.value = []`, `unmatched.value = []`, `participantOptions.value = [...participants.value]`, `resolvedTokenMap.clear()`, `resolvedInputSignature.value = capturedSignature`, and `resolvingBusy.value = false`.
    - In edit mode, all baseline participants remain visible on the right as unchecked「待移除」cards.
  - **Non-empty textarea case (`uniqueTokens.length > 0`)**:
    - Set `resolvingBusy.value = true` and `resolvingError.value = ''`.
    - Locally classify tokens failing `isValidContestText(t, 64)` (over 64 Unicode chars or containing `\0`) as immediately unmatched; chunk the remaining queryable tokens in slices of at most **500 tokens** (`usernames` ≤ 500 + `student_nos` passing `isValidContestText(t, 32)` ≤ 500, always within the backend's `1..=1000` combined identifier limit).
    - For each chunk, send `{ usernames: chunk, student_nos: chunk.filter((t) => isValidContestText(t, 32)) }` to `resolveContestUsers`.
    - **Why dual-column chunked query instead of numeric-first two-pass**:
      - Every token is checked against both `username` (trim + ASCII-only lowercase, ≤ 64 Unicode chars) and `student_no` (trim + exact case-sensitive, ≤ 32 Unicode chars) in a single call for ≤ 500 tokens, eliminating numeric-username shadowing when `A.username == B.student_no` and making local `token → user_id[]` mapping 100% isomorphic to backend `participants.rs:25-39` (`validate_text` + `to_ascii_lowercase` + `WHERE username = ANY($1) OR student_no = ANY($2)`).
      - A token `t` in a chunk is unmatched iff `unmatchedUsernames.has(t) && (!isValidContestText(t, 32) || unmatchedStudentNos.has(t))`.
    - **Stale / mid-flight edit guard after every `await` and before commit**:
      - If `requestEpoch !== resolveEpoch`: another resolve, `resetParticipants()`, `load()`, `setParticipantSelected()`, or component dispose has superseded this request. Silently discard the response without modifying `participantIds`, `participantOptions`, `unmatched`, `resolvedInputSignature`, `resolvedTokenMap`, or `resolvingBusy`.
      - If `rosterInputSignature(participantInput.value) !== capturedSignature`: the user edited the textarea while this latest request was in flight. Clear `resolvingBusy.value = false`, discard the response atomically (preserving the previous confirmed target and keeping `rosterDirty === true`), and emit a warning toast (`名单输入在解析期间已修改，请重新点击「解析名单」确认。`).
    - **Atomic commit on full success**:
      - Only after **all** chunks succeed AND `requestEpoch === resolveEpoch` AND `rosterInputSignature(participantInput.value) === capturedSignature`:
        - Deduplicate matched users by `user_id` into `uniqueMatches`.
        - Replace `participantIds.value = uniqueMatches.map((u) => u.user_id)`.
        - Rebuild `participantOptions.value` combining `uniqueMatches` and baseline `participants.value` (deduplicated by `user_id`, dropping previously resolved non-baseline users removed from the textarea).
        - Rebuild `resolvedTokenMap` mapping each resolved token `t` to its exact matched `user_id[]` (`matchUsersForToken(t, uniqueMatches)`).
        - Set `unmatched.value = uniqueMissed` and `resolvedInputSignature.value = capturedSignature`.
        - Clear `resolvingBusy.value = false`.
    - **On any chunk error (including chunk 2 failure)**:
      - If `requestEpoch === resolveEpoch`, clear `resolvingBusy.value = false` and surface the error (unless auth-handled); leave `participantIds`, `participantOptions`, `unmatched`, `resolvedTokenMap`, and `resolvedInputSignature` untouched so `rosterDirty` stays `true`.
      - If `requestEpoch !== resolveEpoch`, ignore the stale error completely.

### 3. `user_id`-Based Diff Preview & Edit vs Create/Copy Semantics
- Compute diff sets strictly by `user_id`:
  - `baselineIdSet = computed(() => new Set(participants.value.map((user) => user.user_id)))`
  - `selectedIdSet = computed(() => new Set(participantIds.value))`
  - In **edit mode (`contestId !== undefined`)**:
    - `pendingAdditions = participantOptions.filter((u) => selectedIdSet.has(u.user_id) && !baselineIdSet.has(u.user_id))`
    - `pendingRemovals = participants.filter((u) => !selectedIdSet.has(u.user_id))`
    - Right-hand header displays `目标 ${participantIds.length} 人` alongside `+新增 ${pendingAdditions.length}` and `-将移除 ${pendingRemovals.length}` when non-zero (or `无变更` when both are zero).
    - Each card displays a `待新增` badge when in `pendingAdditions` and a `待移除` badge (with muted card styling) when in `pendingRemovals`, alongside existing `已禁用` / `已过期` badges.
    - Order cards in edit mode so changes are immediately visible: `待新增` first, `待移除` next, then retained participants (preserving relative order within each group).
  - In **create / copy mode (`contestId === undefined`)**:
    - No existing contest is being mutated; header keeps `已选 ${participantIds.length} / 共 ${participantOptions.length} 人` and cards omit misleading「待移除」/「待新增」labels while still allowing checking/unchecking copied candidates and resetting via「重置名单」.
- **Unmatched warning banner**: Whenever `unmatched.value.length > 0`, show a compact inline warning banner inside the right-hand roster panel listing unmatched identifiers (and noting pending removal count if `contestId !== undefined && pendingRemovals.length > 0`) in addition to the existing warning toast.

### 4. Server-Verified Set-Preserving Bidirectional Sync on Right-Hand Checkbox Toggle
- Maintain `verifiedTokenMap: Map<string, number[]>` populated **exclusively from actual `POST /api/admin/contests/users/resolve` responses** (cleared on `load()`/`resetParticipants()` so baseline rows from `GET /participants` are never mistaken for full-database proof, while untouched non-roster saves still issue zero resolve or participant requests).
- Define deterministic token matching strictly isomorphic to backend `participants.rs:25-39`:
  - `matchUsersForToken(token, users)`: computes `usernameKey = normalizeAsciiUsername(token)` and `studentNoKey = normalizeStudentNo(token)`, and returns all `user.user_id` in `users` where `(usernameKey !== null && normalizeAsciiUsername(user.username) === usernameKey)` OR `(studentNoKey !== null && user.student_no !== null && normalizeStudentNo(user.student_no) === studentNoKey)`.
  - Never uses JS `String.prototype.toLowerCase()` (which folds non-ASCII Unicode characters such as U+212A `K` to `k`); non-ASCII lookalikes like `Kate` therefore never match `kate` locally and are never treated as covering `kate` during checkbox rewrites, while `KATE` and trimmed `"  kate  "` match and `student_no` remains strictly case-sensitive.
- Expose `async setParticipantSelected(targetUser: ContestRosterUser, selected: boolean)` and bind right-hand PrimeVue `<Checkbox>` as `binary` with `:key="`${user.user_id}-${rosterSyncTick}`"`, `:model-value="selectedIdSet.has(targetUser.user_id)"`, and `@update:model-value="setParticipantSelected(targetUser, Boolean($event))"`.
- **Dirty path (`wasDirty === true`)**:
  - When unchecking, record `removedTokenIds` strictly from the tokens actually removed for `targetUser`, and only attempt to rescue `id ∈ desiredSelected` where `removedTokenIds.has(id) && !coveredIds.has(id)` (never resurrecting users previously deleted manually from the textarea!).
  - Preserve unrelated manually edited tokens verbatim, invalidate in-flight resolve epochs, and set `rosterRequiresResolve = true` so Save remains blocked until the next committed resolve or reset (even if the user later re-types the old text).
- **Clean path (`wasDirty === false`)**:
  - Track checkbox verification independently from roster resolution (`checkboxEpoch` / `checkboxVerifying` vs `resolveEpoch` / `rosterResolving`, with `resolving.busy = rosterResolving || checkboxVerifying`), and drain clean checkbox toggle intents strictly **serially (FIFO `pendingToggleQueue`)** so each toggle computes `desiredSelected` from the latest committed `participantIds` instead of superseding an earlier click.
  - Before committing each clean toggle, verify every unverified token in the current textarea and every candidate identifier (`[user.username, user.student_no]`) needed for `targetUser` or collateral victims via `POST /api/admin/contests/users/resolve` (guarded by `checkboxEpoch`, captured input signature, and captured selected-ID set so late/superseded responses never corrupt state or clear a newer resolve's busy state).
  - Off-contest users returned during verification (e.g. a non-contest user `carol` whose `student_no` equals `alice.username`) populate `verifiedTokenMap` without being added to `participantOptions`, so colliding tokens are detected even when the colliding account is not in the contest baseline!
  - Prune any token mapping to `targetUser` (on uncheck) or to unwanted accounts outside `desiredSelected`, and rescue collateral desired users via `pickVerifiedSafeIdentifier(user, desiredSelected, verifiedTokenMap)` (requiring a server-verified candidate matching `user.user_id` whose full server match set is a subset of `desiredSelected`, preferring single-match identifiers).
  - Verify exact set equality `union(verifiedTokenMap.get(t)) === desiredSelected` across all tokens in the rewritten textarea before committing; on ambiguity, network failure, reset, reload, new resolve, or textarea edit while verifying, cancel pending toggles, increment `rosterSyncTick` (snapping every uncommitted native DOM checkbox back to `selectedIdSet`), and keep `participantIds`, `participantInput`, and `resolvedInputSignature` consistent.

### 5. Unresolved Textarea Guard on Save
- In `save()`, before issuing any core, collaborator, or participant writes:
  - If `rosterDirty.value` is `true`, set `saveField.value = 'roster'`, set `action.error.value = '学生名单有未解析的改动，请先点击「解析名单」确认增减后再保存。'`, emit `notify.warn(...)`, and return `false`.
- Also keep Save disabled while `resolvingBusy.value` is `true`.
- `ContestForm.vue` `saveAndReturn()` focuses `#contest-${saveField.value}` (`#contest-roster`) when `save()` returns `false` and `action.error.value` is set, and renders an inline alert near the roster section whenever `rosterDirty` is true.

## Risks & Mitigations

| Risk | Mitigation |
| --- | --- |
| Mid-flight textarea edits or out-of-order/post-reset resolve responses clear dirty or overwrite newer targets | Monotonic `resolveEpoch` + captured input signature checked after every `await` and before atomic commit; `load`/`reset`/`checkbox`/`dispose` invalidate in-flight epochs. |
| Cross-column collision (`A.username == B.student_no`) breaks checkbox-to-textarea sync or shadows numeric usernames | Chunked dual-column resolve + `token → user_id[]` mapping + pre-commit target-set verification with safe canonical rewrite or explicit ambiguity block. |
| Staff edits contest time/title without touching roster and gets blocked | Prefill `participantInput` + set `resolvedInputSignature` on `load()` / `resetParticipants()`, so untouched roster has `rosterDirty === false`. |
| Staff pastes student numbers replacing usernames and triggers accidental delete+re-add | Diff is computed strictly on resolved `user_id` sets, never raw strings. |
| Staff accidentally clears or pastes wrong column and saves silently | Unresolved edits block Save; resolved removals render explicit `-将移除 N` count,「待移除」badges, and inline unmatched warning banner;「重置名单」restores server baseline in one click. |
| Removing a large roster issues sequential `DELETE /participants/{id}` requests | Preserves existing backend contract without API expansion; save button stays in loading state until completion and already reports partial confirmed actions on failure. |
