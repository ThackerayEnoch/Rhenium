## MODIFIED Requirements

### Requirement: Self-service profile changes follow the global profile policy

The profile update policy MUST gate `PUT /api/users/me` for nickname, email and profile edits when closed (`false`) for callers holding no privileged role (`collaborator`, `user`, or unknown), while exempting callers holding a committed privileged role (`sysadmin`, `admin`, `problem_editor`, or `teacher`) and preserving `user:update:nickname`, password, and administrative account boundaries.

Existing self-service write and cache-invalidation requirements apply only to admitted writes.

#### Scenario: A profile edit is submitted while closed
- **WHEN** a signed-in `collaborator` or `user` attempts a valid self-profile edit while `allow_profile_update` is `false`
- **THEN** the server returns 403 `FeatureDisabled` without altering user data or profile cache state
- **AND** permitted profile reads, administrative record changes, and password flows remain available

#### Scenario: Privileged and mixed-role accounts edit profiles during closure while nickname permission still applies
- **WHEN** a `sysadmin`, `admin`, `problem_editor`, `teacher`, or mixed-role (`teacher` + `user`) caller submits `PUT /api/users/me` while `allow_profile_update` is `false`, or any user submits after reopening (`true`)
- **THEN** the privileged or reopened edit succeeds for allowed fields (still returning 403 when changing nickname without `user:update:nickname`)
- **AND** profile cache epochs and entries are invalidated consistently after commit
