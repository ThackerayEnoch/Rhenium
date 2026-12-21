# Issue tracker delta

## ADDED Requirements

### Requirement: The feedback policy gates ordinary writes and preserves moderation

When feedback is closed, all new issues, owner-level edits and closures, and ordinary replies MUST be rejected. All roles MUST be prohibited from uploading new issue attachments. Existing issue and attachment reads and authorized `issue:manage` text moderation of existing issues MUST remain available.

#### Scenario: A reader attempts ordinary feedback writes after closure
- **WHEN** an otherwise authorized caller tries to create an issue, edit or close an owned issue, comment as a non-moderator, or upload an issue image
- **THEN** the disabled action returns 403 `FeatureDisabled` without changing issues, labels, replies, files or cache state
- **AND** permitted issue and attachment reads continue

#### Scenario: A moderator handles an existing issue while feedback is closed
- **WHEN** a caller with `issue:manage` edits, changes status, replies with text or performs an authorized deletion on an existing issue
- **THEN** the moderation action continues to follow existing authorization, validation and audit rules
- **AND** attempts by that moderator or a sysadmin to upload a new attachment return 403 `FeatureDisabled` without creating a file
- **AND** existing issue-attachment reads enforce their original access rules
