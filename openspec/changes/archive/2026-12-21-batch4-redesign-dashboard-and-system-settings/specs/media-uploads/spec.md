# Media uploads delta

## ADDED Requirements

### Requirement: Avatar and issue image admission follows the corresponding global control

`POST /api/users/me/avatar` and `POST /api/uploads/issue` MUST enforce their feature policies before storing a file. During feedback closure, issue attachment upload MUST reject every role, including moderators and sysadmins. Existing authorized reads and privileged site asset writes retain their original controls.

#### Scenario: Either otherwise valid image upload is disabled
- **WHEN** a signed-in caller uploads a valid avatar or issue image while its feature is disabled
- **THEN** the API returns 403 `FeatureDisabled` without writing a file, removing a prior file, changing a database reference or invalidating profile data
- **AND** previously stored images remain accessible to authorized readers

#### Scenario: Moderator tries to attach a new image during feedback closure
- **WHEN** an issue moderator or sysadmin attempts an issue attachment upload while feedback is closed
- **THEN** the API returns 403 `FeatureDisabled` without storing a new attachment
