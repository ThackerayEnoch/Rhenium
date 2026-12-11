# RBAC Authorization Delta Specification

## MODIFIED Requirements

### Requirement: Active permission catalog excludes permanently disallowed deletion permissions
The flat API permission catalog in `rhenium-auth` and `db/seed/001_init_rbac_languages.sql` MUST exclude `user:delete`, `problem:delete`, and `contest:delete`, maintaining 37 active codes (adding `problem:update:all`, `problem:testcase:manage:all`, and `contest:update:all`). `collaborator` MUST be read-only on problems; `teacher` MUST retain `tag:manage` without `:all` update/testcase permissions; `admin` and `problem_editor` MUST receive `:all` problem/testcase scopes.

#### Scenario: Permission catalog anti-drift verification
- **WHEN** the RBAC permission constants are validated against `db/seed/001_init_rbac_languages.sql`
- **THEN** all 37 active permission codes match 1-to-1 and none of `user:delete`, `problem:delete`, or `contest:delete` appear

#### Scenario: Role scope boundaries prevent unauthorized cross-author edits
- **WHEN** `db/seed/001_init_rbac_languages.sql` seeds role bindings
- **THEN** `collaborator` holds `problem:view:all` without `problem:update`
- **AND** `teacher` holds `problem:update`, `problem:testcase:manage`, and `tag:manage` without `problem:update:all` or `problem:testcase:manage:all`
- **AND** `problem_editor` and `admin` hold `problem:update:all` and `problem:testcase:manage:all`
