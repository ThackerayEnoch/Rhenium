# Spec Delta

## ADDED Requirements

### Requirement: Classic contest administration uses contest terminology and shows creator nickname
Classic contest navigation, breadcrumbs, list and forms MUST use「比赛」for contest-facing labels that previously said「作业」. The admin contest list MUST show `creator_nickname`, fall back to nonblank `creator_username` and then `—`, and retain server paging, search, scope and authorized links.

#### Scenario: Staff navigate and browse the contest list
- **WHEN** staff open the contest management menu and browse or filter the admin contest list
- **THEN** menu, breadcrumb, list and create labels use「比赛」, and each row displays the creator nickname or the defined fallback with existing scope and paging
- **AND** user-entered titles and descriptions, route URLs and contest access rules retain their existing behavior

### Requirement: Classic contest create starts with a valid schedule and reports save outcomes
A fresh Classic contest draft MUST initialize its end two elapsed hours after the existing hour-rounded start. Edit and copy MUST hydrate source instants. The form MUST preserve valid draft values through failures, surface validation and API failures, submit the existing write request once per authorized save and return to the list after confirmed creation.

#### Scenario: Authorized create uses defaults without changing either date
- **WHEN** a caller with `contest:create` opens a fresh form, completes required fields including the lineup and saves without editing either date
- **THEN** the save sends exactly one create request with an end two hours after start, and a confirmed success returns to the management list

#### Scenario: Edit or copy retains loaded schedule and fields
- **WHEN** staff authorized for the respective operation load a contest to edit or copy
- **THEN** the date controls reflect the original UTC instants in local time and existing values populate the form
- **AND** the initial schedule default does not overwrite either supplied timestamp, a protected edit with the existing password left unchanged keeps it, and a protected copy requires a new password

#### Scenario: Invalid input is locatable before any write
- **WHEN** required values are missing, the end is invalid, equal to or earlier than start, or another form field fails local validation
- **THEN** the Classic form sends no write, identifies the failing field or relevant section, focuses or directs the user to it, and keeps the draft for correction

#### Scenario: Server rejection or unconfirmed outcome retains the draft
- **WHEN** a valid save receives a rejection or cannot confirm a response
- **THEN** the form shows a visible error near the save action, retains the draft, redirects only after confirmed creation, and identifies any edit steps already confirmed by the server
