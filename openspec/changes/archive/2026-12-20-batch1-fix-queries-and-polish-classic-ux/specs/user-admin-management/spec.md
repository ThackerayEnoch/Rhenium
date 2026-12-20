# user-admin-management Spec Delta

## MODIFIED Requirements

### Requirement: Administrative user listing and creation enforce permissions and forbid hardcoded default passwords
`GET /api/admin/users` MUST require `user:view:all`, deserialize flat `page`, `page_size`, and `keyword` query parameters directly via `axum::extract::Query` (rejecting unknown parameters), and return paginated user records (roles, disabled/expiry state, last login). `POST /api/admin/users` MUST require `user:create`, validate an explicit strong password (rejecting hardcoded defaults or `"reset"`), and create `user_account`, `user_statistics`, `user_role(user)`, and `operation_log` in one tx.

#### Scenario: Admin lists users with numeric page and page_size query parameters
- **WHEN** an authorized admin requests `GET /api/admin/users?page=1&page_size=15&keyword=alice`
- **THEN** the API deserializes `page = 1` and `page_size = 15` without query string type errors and returns HTTP 200 with paginated matching users
- **AND** a request carrying an undeclared query parameter is rejected with HTTP 400

#### Scenario: Admin creates a single user with an explicit strong password
- **WHEN** an authorized admin posts valid user details and a strong password to `POST /api/admin/users`
- **THEN** the account is created with `password_initialized = false` (unless explicitly opted out), `user_statistics` and default `user` role are created, and an `operation_log` record is written in the same transaction
