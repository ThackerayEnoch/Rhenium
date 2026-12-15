## MODIFIED Requirements

### Requirement: Stateless judger executes tasks via go-judge without DB, Redis, or testcase mounts
`rhenium-judger` MUST consume `judge.task` with manual acks and `Semaphore(max_concurrency)` backpressure, execute code via `go-judge` (sending `Authorization: Bearer <token>` when `GO_JUDGE_TOKEN` is configured), and publish confirm-acked `judge.result` events. It MUST NOT depend on PostgreSQL, Redis, or business crates, and `go-judge` MUST mount no testcase volumes.

#### Scenario: Small and large testcase inputs transfer safely without host mounts or Redis caching
- **WHEN** `rhenium-judger` loads testcase files for a problem from `DATA_DIR/judge/testcase/problem_{id}`
- **THEN** it resolves every filename through `StoragePaths::resolve_existing_file_within` (rejecting path traversal and symlinks)
- **AND** inputs `<= 1 MiB` are transmitted inline via `MemoryFile` while inputs `> 1 MiB` are uploaded via `POST /file` into a bounded in-process LRU `fileId` cache whose evictions and shutdown call `DELETE /file/{id}`

#### Scenario: Configured go-judge token is transmitted as an Authorization Bearer header
- **WHEN** `GO_JUDGE_TOKEN` is configured to a non-empty secret and `rhenium-judger` invokes `go-judge` `/run`, `POST /file`, or `DELETE /file/{id}`
- **THEN** `HttpGoJudgeClient` sends `Authorization: Bearer <token>` on each authenticated request
- **AND** requests without the matching Bearer token are rejected by `go-judge` (`ES_AUTH_TOKEN`) with HTTP 401

#### Scenario: Poison-pill task is rejected to the dead-letter queue without blocking workers
- **WHEN** `rhenium-judger` receives a delivery on `judge.task` that fails JSON deserialization or violates basic task invariants
- **THEN** it rejects the delivery with `requeue = false` so RabbitMQ routes it to `judge.task.dlq`
