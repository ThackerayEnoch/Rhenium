## MODIFIED Requirements

### Requirement: Judge messaging uses the agreed named topology
The judge messaging topology MUST use the exchange `rhenium.judge.exchange`, task queue `judge.task`, result queue `judge.result`, dead-letter exchange `judge.dlx`, and dead-letter queues `judge.task.dlq` and `judge.result.dlq`, declaring all six exchanges and queues as non-durable (`durable = false`) to eliminate broker disk persistence overhead.

#### Scenario: Declare the judge messaging topology
- **WHEN** the API or judger initializes its RabbitMQ messaging resources
- **THEN** it declares or verifies the agreed exchange, task queue, result queue, dead-letter exchange, and dead-letter queues with `durable = false`
- **AND** the task and result queues route rejected or expired messages to their corresponding dead-letter queues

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
