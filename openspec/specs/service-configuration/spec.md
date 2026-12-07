# service-configuration Specification

## Purpose

Defines the runtime configuration boundary between the API service and stateless judger so each process receives only the settings needed for its responsibilities.

## Requirements

### Requirement: API configuration contains API-owned dependencies
The API process MUST obtain its bind address and PostgreSQL, Redis, and RabbitMQ connection settings from API configuration.

#### Scenario: Start API with its required configuration
- **WHEN** the API configuration is loaded
- **THEN** it provides the API bind address and PostgreSQL, Redis, and RabbitMQ connection settings
- **AND** it does not require judger-only settings to be present

### Requirement: Judger configuration excludes business database and cache access
The judger process MUST be configurable without PostgreSQL or business Redis connection settings.

#### Scenario: Load judger configuration
- **WHEN** the judger loads its runtime configuration
- **THEN** it obtains its bind address, RabbitMQ connection settings, and go-judge connection settings
- **AND** it does not read or require `DATABASE_URL` or `REDIS_URL`

#### Scenario: Run judger from the development or production Compose service
- **WHEN** the judger service is configured by the supported development or production Compose file
- **THEN** the service receives no `DATABASE_URL` or `REDIS_URL` environment variable
