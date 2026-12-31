# Spec Delta

## MODIFIED Requirements

### Requirement: Admin contest lifecycle prohibits deletion and supports identifier resolution and roster management
Admin contest endpoints MUST support listing, inspecting, creating (`contest:create`), and updating (`FullManage` only) contests without any contest deletion endpoint (`DELETE /api/admin/contests/{id}` unmounted). Staff MUST be able to resolve existing users by `usernames` or `student_nos` and add or remove existing accounts as `contest_user` participants, including disabled or expired accounts. Collaborators MUST remain active-account-only. Participant mutations MUST audit changes.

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

#### Scenario: Collaborator assignment rejects disabled or expired users
- **WHEN** staff assigns a disabled or expired user through `PUT /api/admin/contests/{id}/collaborators` or `POST /api/admin/contests` `collaborator_ids`
- **THEN** the mutation is rejected and the user is not assigned as a collaborator

## ADDED Requirements

### Requirement: Contest participant roster identifies inactive account status
Contest participant roster cards MUST clearly display each user's username and show prominent disabled and expired status badges when applicable.

#### Scenario: Roster card shows username and applicable status badges
- **WHEN** staff views a contest roster containing a user with a student number and a disabled or expired account
- **THEN** the card clearly shows the username, shows the student number when distinct and the nickname, and displays the applicable 已禁用 and 已过期 badges

#### Scenario: Active roster account has no inactive status badge
- **WHEN** staff views a roster card for a non-disabled account whose expiration is null or in the future
- **THEN** the card shows no disabled or expired badge
