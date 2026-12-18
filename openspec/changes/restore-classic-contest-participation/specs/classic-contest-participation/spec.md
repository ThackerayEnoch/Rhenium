## Purpose

Provide the classic contest hall and participant workflow using Rhenium's contest resources and authorization.

## ADDED Requirements

### Requirement: Contest discovery and enrollment use the current contest authorization

Classic SHALL offer searchable and paginated contest discovery, a contest introduction and enrollment, and authorized contest navigation.

#### Scenario: Guest enrolls in a protected contest
- **WHEN** a guest selects enrollment and signs in
- **THEN** classic restores the enrollment intent and submits the password through the contest join endpoint
- **AND** membership is refreshed from the server after success

#### Scenario: Pre-start tabs reflect the server's staff role
- **WHEN** a contest is upcoming
- **THEN** the problem, rank, and submission tabs remain unavailable to an ordinary participant and are accessible to authorized staff
- **AND** direct access remains subject to the server

### Requirement: Contest problem and judging state are scoped to the selected contest

Classic SHALL show contest-scoped problem limits and language choices and use the real contest and problem IDs for submissions. Practice and contest drafts SHALL be independent.

#### Scenario: The first problem is solved in a contest
- **WHEN** a participant opens contest problem sequence zero and submits code
- **THEN** classic loads sequence zero using the contest endpoint and submits with the response problem ID and the route contest ID
- **AND** the submission list is scoped to the same contest and detail honors server visibility flags

### Requirement: Classic shows server-ranked results and authorized participant communication

Classic SHALL keep server scoreboard order and offer the original ranking table and self-location. Classic SHALL display contest announcements and support listing, creating, reading, and replying to authorized clarification threads.

#### Scenario: Ranked participant finds their row
- **WHEN** a ranked participant selects self-location
- **THEN** classic reveals the participant's row in the server's existing order

#### Scenario: Participant opens and replies to a clarification
- **WHEN** an enrolled participant selects their thread
- **THEN** classic displays the server-provided messages in the legacy chat view and reflects the server's unread state
- **AND** a reply is sent to that thread and is displayed only after server confirmation
