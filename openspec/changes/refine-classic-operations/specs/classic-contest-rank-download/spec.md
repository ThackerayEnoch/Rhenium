## Purpose

Allow authorized contest staff to download the displayed official scoreboard using the legacy result categories.

## ADDED Requirements

### Requirement: Staff can download subsets of the official scoreboard

Classic SHALL offer all-ranked, solved and unsolved spreadsheet downloads to viewers with contest management access. The download SHALL keep the server rank population, relative order and rank numbers, and include authorized roster usernames and nicknames when available.

#### Scenario: Staff export the unsolved subset
- **WHEN** authorized contest staff download unsolved rows
- **THEN** the sheet contains official scoreboard rows with zero solved problems, including ranked users without a submission
- **AND** staff excluded from the server scoreboard remain excluded

#### Scenario: A roster request is denied
- **WHEN** the roster request is denied while preparing a download
- **THEN** Classic shows an error and creates no document

#### Scenario: A regular participant opens the scoreboard
- **WHEN** a regular participant views the scoreboard
- **THEN** Classic offers no export controls and issues no roster request
