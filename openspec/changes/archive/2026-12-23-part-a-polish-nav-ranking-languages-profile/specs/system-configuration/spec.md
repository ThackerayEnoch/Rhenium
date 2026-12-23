## MODIFIED Requirements

### Requirement: A policy change applies to subsequent admissions across instances

Policy MUST be enforced from committed state on every instance. While `ProfileUpdate` or `AvatarUpload` is closed (`false`), committed privileged roles (`sysadmin`, `admin`, `problem_editor`, `teacher`) MUST be exempt, while non-exempt roles (`collaborator`, `user`, unknown) MUST get 403 `FeatureDisabled` before side effects; reopening restores normal permissions. `Submission` and `IssueFeedback` apply to all roles.

#### Scenario: Privileged roles bypass disabled profile update while collaborator and user are blocked
- **WHEN** `site.features.allow_profile_update` is closed (`false`) and later reopened (`true`)
- **THEN** during closure `PUT /api/users/me` succeeds for `sysadmin`, `admin`, `problem_editor`, `teacher`, and mixed-role accounts (while still enforcing `user:update:nickname` and password/admin boundaries), whereas `collaborator` and `user` accounts receive 403 `FeatureDisabled` (`feature = "profile_update"`) without DB writes
- **AND** after reopening, all roles are governed by their normal permissions and validation rules

#### Scenario: A different API instance receives requests after close and reopen
- **WHEN** one instance closes a feature successfully and a non-exempt authorized request is then admitted at another instance
- **THEN** the second instance rejects the request without any action side effects
- **AND** a later request admitted after reopening is governed by the previously applicable permission and validation rules
