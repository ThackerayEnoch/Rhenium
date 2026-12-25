## ADDED Requirements

### Requirement: Compose stacks pass optional ADMIN_BATCH_FIXED_INITIAL_PASSWORD only to rhenium-api without committing secrets
`deploy/compose.dev.yml` and `deploy/compose.prod.yml` MUST pass optional `ADMIN_BATCH_FIXED_INITIAL_PASSWORD: ${ADMIN_BATCH_FIXED_INITIAL_PASSWORD:-}` exclusively to `rhenium-api` (never to `rhenium-judger` or frontend bundles), and `.env.example` / `.env.prod.example` MUST document commented placeholders without committing any real password value.

#### Scenario: Compose rendering passes ADMIN_BATCH_FIXED_INITIAL_PASSWORD to rhenium-api only
- **WHEN** `deploy/compose.dev.yml` and `deploy/compose.prod.yml` are rendered offline with `ADMIN_BATCH_FIXED_INITIAL_PASSWORD` unset or set to a test value
- **THEN** `rhenium-api` receives empty string when unset (keeping fixed-initial-password mode safely unavailable) and receives the configured value when set
- **AND** `rhenium-judger` never receives `ADMIN_BATCH_FIXED_INITIAL_PASSWORD`, and tracked `.env.example` / `.env.prod.example` contain no real secret
