## ADDED Requirements

### Requirement: Classic feedback defaults to issues other than closed

The issue list SHALL support optional exclusion of closed issues from both page items and total count. Classic SHALL use this exclusion for its default active filter and offer explicit all-status and closed filters.

#### Scenario: The feedback list includes open and closed issues
- **WHEN** a user opens the default Classic feedback list
- **THEN** visible non-closed issues are returned and counted across all pages
- **AND** visible closed issues can still be requested through the explicit closed filter

#### Scenario: An exact status is supplied
- **WHEN** an API caller sends both exclusion and an explicit status
- **THEN** the response is filtered by the explicit status
