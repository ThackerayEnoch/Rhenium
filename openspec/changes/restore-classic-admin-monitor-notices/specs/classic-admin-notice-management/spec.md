# Spec Delta

## Purpose

Provides authorized administrators with the classic notice-management view for listing, creating, editing, and deleting site notices through Rhenium's existing notice API.

## ADDED Requirements

### Requirement: Notice management access follows notice permissions
The classic notice-management page MUST be available only to authenticated users with `notice:view`, and create, update, and delete actions MUST additionally require `notice:manage`.

#### Scenario: User without notice permissions opens notice management
- **WHEN** an authenticated user without `notice:view` opens the notice-management route
- **THEN** the application denies access and does not load administrative notice data

### Requirement: Notice table preserves legacy columns with available values
The notice table MUST preserve the legacy title, author, publication time, last-updater, update-time, and action column order, showing available Rhenium values and leaving the last-updater cell blank because the DTO has no updater field.

#### Scenario: Notice row has no author profile
- **WHEN** the notice list contains a row whose author profile is unavailable
- **THEN** the author cell is blank and all other fields remain in their legacy column positions

### Requirement: Authorized users can create and edit notices
Users with `notice:manage` MUST be able to create and edit a notice using its title and content while preserving existing pinning and visibility values during edits.

#### Scenario: Editor saves an existing notice
- **WHEN** a notice manager changes an existing notice's title or content and saves
- **THEN** the notice is updated and the refreshed table reflects the server response

### Requirement: Notice deletion reports the server outcome
Users with `notice:manage` MUST be able to delete a notice, and the page MUST refresh its data only after a successful server response while presenting failures to the user.

#### Scenario: Notice deletion fails
- **WHEN** the server rejects a notice deletion
- **THEN** the notice remains represented by the refreshed server state and the failure is reported

### Requirement: Notice navigation preserves the legacy active-link state
The classic sidebar MUST leave the notice-management link unhighlighted while the mounted notice-management page is open.

#### Scenario: Notice page route does not activate the menu link
- **WHEN** a notice viewer opens `/admin/notices`
- **THEN** the notice-management sidebar link remains without the active-route highlight
