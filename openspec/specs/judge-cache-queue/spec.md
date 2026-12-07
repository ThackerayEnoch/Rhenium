# judge-cache-queue Specification

## Purpose

Defines the Redis-backed pending-judge queue index and lightweight submission-status view used by the API to track queue progress and reduce repeated database reads.

## Requirements

### Requirement: Pending submissions are indexed in FIFO order
After a submission is committed as pending, the API MUST add it to the pending queue index using submission order and MUST add the queue entry before publishing its judge task.

#### Scenario: Enqueue a committed pending submission
- **WHEN** the API commits a submission with pending status
- **THEN** it adds the submission to the Redis pending queue in FIFO order based on its submission identifier
- **AND** it publishes the corresponding judge task only after the queue index update succeeds

#### Scenario: A submission is committed while Redis is unavailable
- **WHEN** the API cannot update the pending queue index after committing a pending submission
- **THEN** it does not publish that submission's judge task as though queue tracking succeeded
- **AND** the failure remains visible for retry or reconciliation

### Requirement: Queue position counts earlier pending submissions
For a pending submission present in the queue index, the API MUST report the number of earlier pending submissions in FIFO order.

#### Scenario: Query the position of an indexed pending submission
- **WHEN** the API calculates the queue position for a pending submission in the Redis queue index
- **THEN** the position equals the count of indexed submissions ordered before it
- **AND** the first queued submission has zero submissions ahead

#### Scenario: Query a submission missing from the queue index
- **WHEN** the API calculates queue position for a pending submission that is absent from the Redis queue index
- **THEN** it treats the submission as having no known earlier queued submissions
- **AND** it does not report a negative queue position

### Requirement: Judge status cache contains only lightweight status data
The Redis judge-status cache MUST contain status and progress metadata without submission source code or unbounded diagnostic output.

#### Scenario: Cache an intermediate judge status
- **WHEN** the API stores a pending, compiling, or judging status update
- **THEN** the cached value contains submission identity, judge version, status, bounded progress metadata, and update time
- **AND** it does not contain source code or full error output

#### Scenario: Cache a terminal judge status
- **WHEN** the API stores a terminal judge status
- **THEN** the cached status receives a terminal-state retention policy distinct from the short-lived intermediate-state policy
- **AND** a later judge version cannot be overwritten by an older version
