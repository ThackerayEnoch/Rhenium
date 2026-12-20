# issue-tracker Spec Delta

## ADDED Requirements

### Requirement: Issue listing supports excluding closed issues and Classic feedback hides them by default
`GET /api/issues` MUST accept an optional boolean `exclude_closed` query parameter (defaulting to `false`) that omits `status = 4` issues from both total count and page items when `true`. The Classic feedback page MUST hide closed issues by default (`exclude_closed = true`) while providing a toggle to display them and allowing explicit selection of status `4` (`已关闭`).

#### Scenario: Calling GET /api/issues with exclude_closed=true omits closed issues
- **WHEN** a caller requests `GET /api/issues?exclude_closed=true` while both open (`status = 0..=3`) and closed (`status = 4`) visible issues exist
- **THEN** the response total and items contain only non-closed issues
- **AND** omitting `exclude_closed` continues returning all statuses including `status = 4`

#### Scenario: Classic feedback page hides closed issues by default and honors toggle or explicit status 4
- **WHEN** `IssueReport.vue` loads initially
- **THEN** it requests `GET /api/issues` with `exclude_closed = true`
- **AND** enabling the show-closed toggle or explicitly choosing status `已关闭 (4)` omits `exclude_closed = true` so closed issues are displayed
