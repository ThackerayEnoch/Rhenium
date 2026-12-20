## Purpose

Make judging and infrastructure health visible to authorized operators alongside read-only diagnostic detail.

## ADDED Requirements

### Requirement: The dashboard presents real monitor metrics and isolated diagnostic panels

The dashboard SHALL show a responsive summary of service health, queue state, recent verdicts, errors and audit history. Authorized operators SHALL be able to open a read-only list of stuck submissions from the queue summary.

#### Scenario: One monitor resource cannot be loaded
- **WHEN** one dashboard resource fails and another succeeds
- **THEN** the dashboard shows the successful resource and offers a retry for the failed resource

#### Scenario: An operator opens stuck submissions
- **WHEN** an authorized operator opens the stuck-submission list
- **THEN** the view reads the current list through the monitor API and displays its returned data
