# Spec Delta

## Purpose

Provide the classic feedback workflow using Rhenium's existing issue, session, moderation, and media behavior.

## ADDED Requirements

### Requirement: Feedback is discoverable and filterable in classic

The classic feedback item MUST lead to the issue list and remain active on creation and detail routes. The list MUST use server paging and expose the existing filters for tag, status, priority, and current author.

#### Scenario: Filtering changes the visible collection
- **WHEN** a visitor changes a filter or selects all statuses
- **THEN** the results and totals reflect the authorized server query starting at its first page
- **AND** all statuses include closed issues

#### Scenario: A guest chooses their own feedback
- **WHEN** a guest selects the personal scope
- **THEN** sign-in returns them to the list in that scope

### Requirement: Signed-in users can contribute through the classic feedback views

The classic interface MUST provide issue creation and chronological comments using the existing resource permissions. It MUST use the service's required fields and issue limits.

#### Scenario: An inaccessible detail uses the missing issue state
- **WHEN** the service returns issue-not-found for a missing or inaccessible issue
- **THEN** the detail shows the same missing issue state and offers a return to the list

#### Scenario: A guest wants to comment
- **WHEN** a guest opens a visible open issue and chooses to sign in to comment
- **THEN** the sign-in flow returns them to that detail

### Requirement: Feedback actions follow ownership and moderation permissions

The classic detail MUST offer the relevant actions for owners and authorized moderators. Destructive moderation actions MUST require confirmation.

#### Scenario: Detail actions follow the title on narrow screens

- **WHEN** an owner or moderator opens a detail below the classic two-column breakpoint
- **THEN** the available header actions appear below the title and metadata, before the description
- **AND** at or above that breakpoint the actions appear beside the title and metadata

#### Scenario: An issue is closed
- **WHEN** an ordinary visitor or author opens a closed issue
- **THEN** they cannot comment or reopen it
- **AND** an authorized moderator viewing the issue can comment or reopen it

#### Scenario: A moderator deletes a comment
- **WHEN** an authorized moderator confirms deleting a comment and the server succeeds
- **THEN** the deleted comment no longer appears in the issue

### Requirement: Inline image drafts can be recovered after upload failures

The editor MUST preview staged local images and use the existing issue image upload when submitting. The editor MUST explain the public accessibility of uploaded image addresses.

#### Scenario: A later image fails to upload
- **WHEN** an image upload succeeds and a subsequent upload fails
- **THEN** the form or comment draft remains editable and is not submitted
- **AND** retrying reuses the successful image address
