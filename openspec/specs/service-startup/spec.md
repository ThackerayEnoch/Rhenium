# service-startup Specification

## Purpose

Defines when Rhenium services may begin accepting HTTP traffic based on the availability of their required infrastructure dependencies, without expanding the public HTTP health contract.

## Requirements

### Requirement: API startup fails when a required dependency is unavailable
The API process MUST successfully connect to PostgreSQL, Redis, and RabbitMQ before it begins listening for HTTP requests.

#### Scenario: A required API dependency cannot be reached
- **WHEN** PostgreSQL, Redis, or RabbitMQ cannot be connected to during API startup
- **THEN** startup returns an error and the process exits unsuccessfully
- **AND** the API does not begin listening for HTTP requests

#### Scenario: All required API dependencies are reachable
- **WHEN** the API connects successfully to PostgreSQL, Redis, and RabbitMQ during startup
- **THEN** it may begin listening for HTTP requests

### Requirement: Judger startup fails when RabbitMQ is unavailable
The judger process MUST successfully connect to RabbitMQ before it begins listening for HTTP requests.

#### Scenario: RabbitMQ cannot be reached by the judger
- **WHEN** the judger cannot connect to RabbitMQ during startup
- **THEN** startup returns an error and the process exits unsuccessfully
- **AND** the judger does not begin listening for HTTP requests

#### Scenario: RabbitMQ is reachable by the judger
- **WHEN** the judger connects successfully to RabbitMQ during startup
- **THEN** it may begin listening for HTTP requests

### Requirement: Infrastructure startup does not change the public health contract
Dependency connection checks MUST complete before service binding, and MUST NOT change the existing public `/health` response or introduce a readiness endpoint in this change.

#### Scenario: Anonymous health request after successful startup
- **WHEN** an unauthenticated client requests the existing `/health` endpoint after the service has started
- **THEN** the endpoint retains its existing public response behavior
- **AND** no new readiness HTTP endpoint is required by this capability
