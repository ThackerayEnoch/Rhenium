## MODIFIED Requirements

### Requirement: Classic contest create starts with a valid schedule and reports save outcomes
A fresh Classic contest draft MUST initialize its end two elapsed hours after the existing hour-rounded start and provide natural, plain-language Chinese tooltip descriptions on the access-mode `?` icon (`公开`, `私有`, `保护`). Edit and copy MUST hydrate source instants. The form MUST preserve valid draft values through failures, surface validation and API failures, submit the existing write request once per authorized save and return to the list after confirmed creation.

#### Scenario: Authorized create uses defaults without changing either date
- **WHEN** a caller with `contest:create` opens a fresh form, completes required fields including the lineup and saves without editing either date
- **THEN** the save sends exactly one create request with an end two hours after start, and a confirmed success returns to the management list

#### Scenario: Access-mode help icon displays natural descriptions for all three modes
- **WHEN** an administrator inspects the blue `?` help icon next to「比赛权限」on create or edit contest form
- **THEN** the tooltip clearly explains `公开`, `私有`, and `保护` visibility and join rules in natural Chinese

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
