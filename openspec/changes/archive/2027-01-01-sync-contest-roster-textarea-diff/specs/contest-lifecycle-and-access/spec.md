## ADDED Requirements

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
