# judge-messaging Specification

## Purpose

Defines the RabbitMQ contract between the API and judger for judge-task and judge-result delivery, including durable routing, publisher confirmation, consumer acknowledgements, and dead-letter handling.

## Requirements

### Requirement: Judge messaging uses the agreed named topology
The judge messaging topology MUST use the exchange `rhenium.judge.exchange`, task queue `judge.task`, result queue `judge.result`, dead-letter exchange `judge.dlx`, and dead-letter queues `judge.task.dlq` and `judge.result.dlq`, declaring all six exchanges and queues as non-durable (`durable = false`) to eliminate broker disk persistence overhead.

#### Scenario: Declare the judge messaging topology
- **WHEN** the API or judger initializes its RabbitMQ messaging resources
- **THEN** it declares or verifies the agreed exchange, task queue, result queue, dead-letter exchange, and dead-letter queues with `durable = false`
- **AND** the task and result queues route rejected or expired messages to their corresponding dead-letter queues

### Requirement: Judge messages use plain JSON encoding
Judge task and result messages MUST be encoded as JSON without broker-specific type metadata.

#### Scenario: Publish a judge task or result
- **WHEN** the API or judger publishes a judge task or result message
- **THEN** the message body is valid JSON for the corresponding message contract
- **AND** the message does not require a broker-specific type header to deserialize

### Requirement: Judge messages carry distinct problem and submission versions
Judge task and result messages MUST identify the problem judge-data version and submission judge-attempt version separately so cached testcase selection and submission compare-and-set use the correct version.

#### Scenario: Publish a task for a versioned submission
- **WHEN** the API publishes a judge task
- **THEN** the message carries `problem_judge_version` for the problem configuration/testcase version
- **AND** it carries `submission_judge_version` for the submission attempt version

#### Scenario: Return a result for a versioned task
- **WHEN** the judger publishes the result for a task
- **THEN** the result carries both versions from that task
- **AND** the API can use the submission judge version to reject a stale result without confusing it with the problem judge-data version

### Requirement: Judge publishers confirm broker acceptance
A judge task or result publish MUST use non-persistent delivery (`delivery_mode = 1`) and MUST be considered successful only after RabbitMQ confirms the publication. `MqClient` MUST provide a scoped multi-channel pipelined batch publisher (`MqBatchPublisher`) with bounded channel init/close, shared chunk deadline, completion-time (`observed_at`) attribution, `task_id` index tracking, and `NotSent` vs `Unconfirmed` distinction.

#### Scenario: Broker confirms a published judge message
- **WHEN** RabbitMQ confirms a published non-persistent (`delivery_mode = 1`) judge task or result
- **THEN** the publisher may report the publication as accepted

#### Scenario: Broker does not confirm a published judge message
- **WHEN** RabbitMQ rejects or does not confirm a published judge task or result
- **THEN** the publisher reports a delivery failure
- **AND** it does not treat the message as confirmed

#### Scenario: Scoped multi-channel batch publisher preserves on-time confirmations, handles channel exhaustion without deadlock, and distinguishes unsent from unconfirmed items
- **WHEN** a scoped `MqBatchPublisher` (up to 4 dedicated channel-owned workers isolated from the resident single-publish channel) publishes chunks while one channel blocks or all channels fail mid-flight, or while a chunk hits its shared deadline with an on-time Ack (delayed reaping), a late Ack arriving after deadline, a task panic, and trailing unattempted items
- **THEN** healthy sibling channel workers continue concurrently, single-item publishes never borrow batch channels, and when all channels fail mid-flight all workers exit cleanly so the scheduler completes remaining items in bounded time without deadlock
- **AND** on-time Acks (`observed_at <= deadline`) are preserved at their original index, late Acks are not counted as success, task failures map accurately via `task_id -> local_idx`, unattempted items are marked `NotSent` (`delivery_uncertain = false`), and only sent-but-unconfirmed items are marked `Unconfirmed` (`delivery_uncertain = true`)

### Requirement: Judge consumers acknowledge only handled messages
Judge task and result consumers MUST use explicit acknowledgements and MUST NOT acknowledge a message before its handling outcome is known.

#### Scenario: Successfully handle a judge message
- **WHEN** a consumer finishes handling a valid judge message
- **THEN** it acknowledges that delivery to RabbitMQ

#### Scenario: Reject an unprocessable judge message
- **WHEN** a consumer determines that a judge message cannot be processed
- **THEN** it rejects the delivery without requeueing it indefinitely
- **AND** the message is routed through the corresponding dead-letter topology

### Requirement: Internal judge task and result payloads are self-contained without exposing internal contracts in HTTP OpenAPI
`InternalJudgeTask` MUST carry source code, language metadata, `judge_mode`, `judge_case_mode` (defaulting to `fail_fast`), SPJ/interactive source and language, `remove_end_blank`, limits, and testcase metadata (without file bytes) so `rhenium-judger` runs without PostgreSQL. `InternalJudgeResult` MUST carry `cases`, and `Started` MAY advance directly to `Judging` for interpreted languages. Legacy `JudgeTaskMessage` MUST remain absent from OpenAPI and `contracts/ts/`.

#### Scenario: Self-contained judge task and per-case result round-trip through JSON
- **WHEN** `InternalJudgeTask` (including `judge_case_mode`) and `InternalJudgeResult` (with per-case results) are serialized and deserialized as plain JSON
- **THEN** all execution metadata, `judge_case_mode` (defaulting to `fail_fast` if absent), dual versions (`problem_judge_version`, `submission_judge_version`), and per-case outcomes round-trip faithfully without testcase file bytes
- **AND** `contracts/openapi.json` and `contracts/ts/` contain no `JudgeTaskMessage` schema
