## ADDED Requirements

### Requirement: Classic notice administration requires notice management permission

The Classic admin notices route MUST require `notice:manage`. The Classic top navigation MUST show the administration entry only when the session can access at least one implemented administration route.

#### Scenario: An ordinary user opens the Classic site

- **WHEN** a signed-in user has no permissions granting access to an implemented administration route
- **THEN** the top navigation omits the administration entry and direct access to the notice administration route shows the forbidden surface

#### Scenario: A notice manager opens the Classic site

- **WHEN** a signed-in user has `notice:manage`
- **THEN** the notice management route is available and the user has an administration entry
