## MODIFIED Requirements

### Requirement: Avatar and issue image admission follows the corresponding global control

`POST /api/users/me/avatar` and `POST /api/uploads/issue` MUST enforce their feature policies before storing a file. When `allow_avatar_upload` is closed, committed privileged roles (`sysadmin`, `admin`, `problem_editor`, `teacher`) MUST be exempt, while non-exempt roles (`collaborator`, `user`) MUST fail with 403 `FeatureDisabled` before disk write; in-transaction checks validate session epoch before policy. Issue uploads reject every role during closure.

#### Scenario: Either otherwise valid image upload is disabled
- **WHEN** a `collaborator` or `user` uploads a valid avatar while `allow_avatar_upload` is `false`, or any signed-in caller uploads an issue image while `allow_issue_feedback` is `false`
- **THEN** the API returns 403 `FeatureDisabled` without writing a file, removing a prior file, changing a database reference or invalidating profile data
- **AND** previously stored images remain accessible to authorized readers

#### Scenario: Privileged role uploads avatar while global avatar upload is disabled and concurrent changes roll back cleanly
- **WHEN** a `sysadmin`, `admin`, `problem_editor`, `teacher`, or mixed-role account uploads a valid avatar via `POST /api/users/me/avatar` while `allow_avatar_upload` is `false`
- **THEN** the upload succeeds, updates `user_account.avatar_url`, and invalidates `UserProfile` cache
- **AND** if real RBAC demotion (advancing `user_session`) commits before the avatar row lock and Step A `tx_check::actor` re-check, the upload fails with 401 `AuthTokenExpired`; if `allow_avatar_upload` flips to `false` before Step B reads committed policy on a valid `collaborator` or `user` session, the upload fails with 403 `FeatureDisabled` — in both rollback paths the newly written temp file is deleted, prior avatar file and DB reference stay unchanged, and no upload-caused `user_profile` epoch increment occurs; a policy closure committed after Step B admits an upload does not retroactively abort it, and the next non-exempt upload fails with 403 `FeatureDisabled` and zero disk write

#### Scenario: Moderator tries to attach a new image during feedback closure
- **WHEN** an issue moderator, teacher, or sysadmin attempts an issue attachment upload while feedback is closed
- **THEN** the API returns 403 `FeatureDisabled` without storing a new attachment
