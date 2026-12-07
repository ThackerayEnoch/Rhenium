# Rhenium 核心基础设施与第一阶段加固设计文档

- **状态日期**：2026-12-07
- **覆盖范围**：核心基础设施接入（OpenSpec 变更 `configure-core-infrastructure`）、工程与脚本治理加固、以及第一轮 Rust 后端深度审计修复（`Fix-Batch 1 ~ 3`）。
- **对应基线提交**：
  - `d5604ec` — 工程治理（workspace lints、`clippy.toml`、`deny.toml`、OpenSpec 指南）
  - `1178f60` — 核心基础设施落地（PostgreSQL 连接池、Redis 判题缓存与队列、RabbitMQ 拓扑、有序迁移台账与 OpenSpec 归档）
  - `76c6148` — 构建脚本工具链路径自动发现（`tool-path.sh`）与 `fmt` 目标
  - `8197408` — 安全漏洞修复（RustSec）、MQ 持久化与通道隔离、缓存防脏读/降级、强类型 `JudgeStatus`、超时控制、强类型 `AppState` 与优雅停机

---

## 1. 设计背景与目标

在进入具体业务域（用户、题库、比赛、提交、判题）编码之前，Rhenium 必须先建立一套**边界清晰、Fail-Fast、可观测、抗乱序、可安全演进**的核心基础设施层。本阶段解决的核心问题包括：

1. **进程职责与依赖隔离**：旧版配置将 API 与 Judger 混为一体，存在 `rhenium-judger` 误读数据库/Redis 配置的风险；必须强制确立 `rhenium-judger` 的**无状态算力节点**边界。
2. **有序且可追踪的数据库迁移**：原有脚本仅通过检测 `user_account` 表是否存在来决定是否执行 `0001_init.sql`，无法平滑演进 `0002+` 增量迁移。
3. **判题链路并发与乱序防护**：重判（Rejudge）场景下，旧判题结果晚于新判题结果到达时，必须在消息协议、Redis 缓存与数据库层具备防回退能力。
4. **消息与缓存可靠性**：需要显式的 RabbitMQ 拓扑、发布确认（Publisher Confirms）、消息持久化、发布/消费通道隔离、手动 ACK 与死信队列，以及 Redis 缓存防击穿、防脏读、损坏数据降级能力。
5. **生产级运行基础**：启动阶段强依赖 Fail-Fast 探活、HTTP 客户端边界超时、Ctrl-C / `SIGTERM` 优雅停机、安全脱敏错误响应，以及 0 漏洞/0 Lint 告警的依赖供应链治理。

---

## 2. 关键架构决策总览

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| 服务配置与进程边界 | 拆分为 `ApiConfig` 与 `JudgerConfig`；`rhenium-judger` 不读 `DATABASE_URL` / `REDIS_URL` | 保证 Judger 无状态，阻断沙箱侧凭证横向渗透风险 |
| 数据库迁移机制 | 保留脚本驱动（容器内 `psql`），引入 `public.schema_migrations` 原子事务台账 | 避免应用启动时自动改表；支持存量 `0001` 基线安全认领与幂等重跑 |
| 判题双版本协议 | 新增内部消息 `InternalJudgeTask` / `InternalJudgeResult`，拆分 `problem_judge_version` 与 `submission_judge_version` | 前者锁定测试数据快照，后者防重判乱序覆写；同时不破坏已导出的 `JudgeTaskMessage` 契约 |
| 判题状态建模 | 在 `rhenium-core` 定义 `#[repr(i16)] JudgeStatus`（13 个 Phase-1 ACM 状态码） | 消除魔法数字，JSON 仍序列化为 `i16`，反序列化严格拒绝非法状态码 |
| Redis 队列与状态缓存 | `ZSet`（`score=member=submission_id`）实现 FIFO 排队；`String JSON` 存受限进度元数据 + Lua 单调 CAS | 源码/测试点/全量诊断不入 Redis；防止重判乱序和旧进度回退 |
| 本地 L1 缓存定位 | `moka` `l1_json` 收窄为 2 秒 Singleflight 合并层，装载完成后主动 `invalidate` | 消除多实例/后台写库场景下本地缓存长时脏读风险 |
| RabbitMQ 拓扑与通道 | 单直连交换机 `rhenium.judge.exchange` + `judge.dlx`；`delivery_mode(2)` 持久化；发布通道与消费通道隔离 | 遵循 AMQP 通道最佳实践，避免 `confirm_select` 与 `basic_qos` 互相干扰 |
| API 状态注入与停机 | `AppState` + `FromRef` 替代 `Extension`；`rhenium-api` / `rhenium-judger` 均接入优雅停机 | 编译期检查状态依赖完整性；进程退出时安全排空请求并关闭 `PgPool` |

---

## 3. 基础设施拓扑与数据流

```mermaid
flowchart LR
    Op["运维/开发脚本<br/>scripts/infra-up / rhenium<br/>db-migrate.sh/.ps1"] -->|容器 psql 事务迁移| PG["PostgreSQL 16<br/>schema_migrations<br/>submission.judge_version"]

    Api["rhenium-api<br/>AppState (PgPool / CacheClient / MqClient)<br/>Fail-Fast + Graceful Shutdown"] -->|sqlx PgPool| PG
    Api -->|RedisKey + Lua CAS + ZSet| Redis["Redis 7<br/>rhenium:judge:queue:pending<br/>rhenium:judge:status:id"]
    Api -->|Publish Confirm + delivery_mode=2| RMQ["RabbitMQ 3.13<br/>rhenium.judge.exchange<br/>judge.task / judge.result<br/>judge.dlx -> *.dlq"]
    Api -.->|预留内部 HTTP| Judger

    RMQ -->|MqConsumer 独立通道 + 手动 ACK| Judger["rhenium-judger (无状态)<br/>JudgerConfig + Semaphore<br/>reqwest 5s/180s 超时"]
    Judger -->|Publish Confirm| RMQ
    Judger -.->|沙箱调用 (待业务接入)| GoJudge["go-judge<br/>internal_judge_net"]
```

---

## 4. 分模块详细设计

### 4.1 配置拆分与环境隔离

- **实现位置**：[`backend/crates/rhenium-infra/src/config.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/config.rs)
- **核心设计**：
  - `ApiConfig`：持有 `bind_addr`（默认 `0.0.0.0:8080`）、`postgres: PgConfig`、`redis_url`（校验 `redis://` 或 `rediss://`）、`mq: MqConfig`、`judger_internal_url`（校验 `http://` 或 `https://`）。
  - `JudgerConfig`：持有 `bind_addr`（默认 `0.0.0.0:8090`）、`mq: MqConfig`、`go_judge_url`（校验 `http://` 或 `https://`）、`go_judge_token`、`max_concurrency`（默认 `8`，必须 `> 0`）。
  - 两者均通过 `from_lookup(impl Fn(&str) -> Option<String>)` 解析环境变量，既方便真实进程注入 `std::env::var`，也允许单元测试在不触碰全局进程环境变量（符合 `clippy.toml` 禁用 `std::env::set_var`）的情况下完整覆盖所有合法/非法组合。
  - 同步在 `deploy/compose.dev.yml`、`deploy/compose.prod.yml` 与 `.env.example` 中对齐：`rhenium-api` 显式透传 5 个连接池参数与 `AMQP_CONSUMER_PREFETCH`，`rhenium-judger` 彻底剥离数据库/Redis 环境变量与 `depends_on`。

### 4.2 PostgreSQL 连接池与有序迁移台账

- **连接池设计**（[`backend/crates/rhenium-infra/src/db.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/db.rs)）：
  - `PgConfig` 暴露 5 项可调参数与默认值：`max_connections=20`、`min_connections=2`、`acquire_timeout_secs=5`、`idle_timeout_secs=600`、`max_lifetime_secs=1800`。
  - `validate()` 拒绝空 URL、`max_connections == 0`、`min_connections > max_connections` 及任一非正超时；`connect()` 构建 `PgPoolOptions` 并 Fail-Fast 连接；`db::ping()` 执行 `SELECT 1` 验证实际可用性。
- **增量 Schema 与迁移台账**：
  - [`db/migrations/0002_submission_judge_version.sql`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/db/migrations/0002_submission_judge_version.sql)：向 `submission` 表添加 `judge_version BIGINT NOT NULL DEFAULT 1`，用于拒绝过期重判回包。
  - [`scripts/lib/db-migrate.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/lib/db-migrate.sh) 与 [`scripts/lib/db-migrate.ps1`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/lib/db-migrate.ps1)：
    - 创建 `public.schema_migrations (version BIGINT PRIMARY KEY, filename TEXT NOT NULL, applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW())`。
    - **存量库安全认领**：当台账为空且库非空时，校验 8 个核心锚点表（`user_account`、`role`、`problem`、`contest`、`submission`、`submission_case`、`user_statistics`、`system_config`）均存在且 `submission.judge_version` 缺失或类型完全匹配，才补记 `version=1 (0001_init.sql)`；否则直接中止报错，防止误操作陌生数据库。
    - **数字升序与单事务原子提交**：解析 `[0-9]*_*.sql` 前缀按数值升序排序并禁止重复版本号；每个未执行迁移与其 `INSERT INTO public.schema_migrations` 拼接后通过 `psql -v ON_ERROR_STOP=1 -1` 在**同一事务**内提交。
  - [`scripts/tests/migration-bootstrap.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/tests/migration-bootstrap.sh)：使用 mock `psql` 验证空库全量初始化、存量 `0001` 基线认领、二次执行幂等、非基线脏库拒绝以及重复版本号拒绝。

### 4.3 Redis 缓存、FIFO 排队与单调 CAS

- **键空间注册中心**（[`backend/crates/rhenium-infra/src/cache/keys.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/keys.rs)）：
  - 统一由 `RedisKey<'a>` 枚举管理全系统键名与默认 `TtlPolicy`（`Fixed`、`Jittered` 防雪崩、`KeepTtl`）。
  - 判题相关核心键：
    - `RedisKey::JudgePendingQueue` -> `rhenium:judge:queue:pending`（`ZSet`，`KeepTtl`）
    - `RedisKey::SubmissionStatus(id)` -> `rhenium:judge:status:{id}`（`String` JSON）
  - `RedisKey::judge_status_ttl(status: JudgeStatus)`：中间态（`Pending=5` / `Compiling=6` / `Judging=7`）固定 `30s`；终态抖动 `1800s ± 15%`（`1530s ~ 2070s`）。
- **缓存客户端设计**（[`backend/crates/rhenium-infra/src/cache/client.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/client.rs)）：
  - **FIFO 队列操作**：`enqueue_pending_submission`（`ZADD` 以 `submission_id` 同时作为 score 和 member）、`remove_pending_submission`（`ZREM`）、`pending_queue_ahead`（`ZRANK` 返回 `Option<u64>`，严格区分队首 `Some(0)` 与不在队列 `None`）、`list_pending_head`（`ZRANGE`）。
  - **受限状态快照 `JudgeStatusCache`**：仅包含 9 个有界字段（`submit_id`、`submission_judge_version`、`status: JudgeStatus`、`passed_cases`、`total_cases`、`time_ms`、`memory_kb`、`judger_node`、`updated_at`），严禁写入源码、测试点内容或完整编译/运行诊断；`validate()` 校验非负、通过数不大于总数且节点名长度 `<= 128`。
  - **Lua 单调 CAS（`upsert_submission_status_cas`）**：
    1. 现有值缺失、JSON 损坏或缺少版本号时允许覆写；
    2. 优先比较 `submission_judge_version`（仅严格更大直接接受，更小直接拒绝）；
    3. 同版本下比较阶段秩（`Pending=1 < Compiling=2 < Judging=3 < 终态=4`）；
    4. 同版本同为 `Judging` 时，仅当新 `passed_cases` 严格递增（或从空变为有值）才接受。
  - **防脏读与损坏降级**：
    - `get_or_load` 中 `l1_json`（`moka`）TTL 收窄至 `2s` 仅作同进程 Singleflight 并发回源合并，加载结束立即调用 `l1_json.invalidate(&key_str)`；
    - `get_submission_status` 经 `decode_cached_judge_status` 解码，若缓存损坏或含未知状态码则打 `tracing::warn!` 并返回 `Ok(None)` 交由上层回源数据库；
    - `invalidate_many` 与 `count_online_tokens` 在 Redis `DEL` / `ZREMRANGEBYSCORE` 失败时显式记录 `tracing::warn!` 而非静默吞错。

### 4.4 RabbitMQ 拓扑与可靠性保障

- **实现位置**：[`backend/crates/rhenium-infra/src/mq.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/mq.rs)
- **拓扑结构（全部 `durable: true`）**：
  - 主直连交换机：`rhenium.judge.exchange`（Direct）
  - 死信直连交换机：`judge.dlx`（Direct）
  - 主队列与死信绑定：
    - `judge.task`（routing key `judge.task`）— 死信路由至 `judge.dlx` / `judge.task.dlq`
    - `judge.result`（routing key `judge.result`）— 死信路由至 `judge.dlx` / `judge.result.dlq`
- **连接与消息可靠性**：
  - `MqConfig::validate()` 校验 `amqp://`/`amqps://` 与 `consumer_prefetch > 0`（代码默认 `8`，Compose 默认 `16`）；连接超时 `5s`，发布确认超时 `10s`。
  - **发布通道与消费通道隔离**：`MqClient` 持有共享 `Arc<Connection>` 与专用 `publish_channel`（启用 `confirm_select`）；每次调用 `consume(queue, tag)` 为该消费者创建独立 AMQP `Channel`，单独设置 `basic_qos(consumer_prefetch)` 与 `no_ack: false`（强制手动 ACK），返回 `MqConsumer` 封装其专属通道的 `ack(delivery_tag)` 与 `reject(delivery_tag, requeue)`（异常消息用 `requeue=false` 投递死信队列）。
  - **消息持久化与严格确认**：`publish_json` 发送纯 JSON 字节（无 `__TypeId__` 头），携带 `content_type = "application/json"`、`delivery_mode = 2`（持久化）与 `mandatory = true`；仅当 `Confirmation::Ack(None)`（已确认且未被退回）时返回 `Ok(())`。

### 4.5 内部判题契约与强类型状态机

- **实现位置**：[`backend/crates/rhenium-core/src/judge.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/judge.rs)
- **核心设计**：
  - `JudgeStatus`：13 个 Phase-1 ACM 状态码（`Cancelled=-4`、`PresentationError=-3`、`CompileError=-2`、`WrongAnswer=-1`、`Accepted=0`、`TimeLimitExceeded=1`、`MemoryLimitExceeded=2`、`RuntimeError=3`、`SystemError=4`、`Pending=5`、`Compiling=6`、`Judging=7`、`SubmittedFailed=10`），提供 `as_i16()`、`from_i16()`、`is_intermediate()`、`state_rank()` 与严格整数 JSON Serde。
  - `InternalJudgeTask` / `InternalJudgeResult` / `JudgeResultState`（`Started` / `Progress` / `Finished`）：仅供 RabbitMQ 内部通信，**不派生 `ToSchema` / `TS`**，同时携带 `problem_judge_version` 与 `submission_judge_version`，并通过 `InternalJudgeResult::is_stale_for(current_version)` 判定过期消息。
  - `JudgeTaskMessage`：保留原导出结构不变，维持 `contracts/openapi.json`、`contracts/ts/` 与 `frontend/src/api/generated/schema.d.ts` 零漂移。

### 4.6 服务装配、超时控制、错误处理与优雅停机

- **`rhenium-api`**（[`backend/apps/rhenium-api/src/main.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-api/src/main.rs)）：
  - 启动顺序：`ApiConfig::from_lookup` -> `connect_dependencies`（依次连接并 `ping` PostgreSQL、连接并 `ping` Redis、连接 RabbitMQ 并声明拓扑）-> 任一失败即 Fail-Fast 退出，绝不在依赖未就绪时监听端口。
  - 以强类型 `AppState`（实现 `FromRef` 导出 `CacheClient`、`PgPool`、`MqClient`、`String`）替代原 `Extension`，由编译器保障子状态提取安全。
  - `axum::serve(...).with_graceful_shutdown(shutdown_signal())` 监听 Ctrl-C 与 Unix `SIGTERM`，退出服务后显式执行 `pool.close().await`。
- **`rhenium-judger`**（[`backend/apps/rhenium-judger/src/main.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-judger/src/main.rs)）：
  - 启动顺序：`JudgerConfig::from_lookup` -> `connect_required_mq`（RabbitMQ Fail-Fast）-> 构建 `JudgerState`（`Semaphore(max_concurrency)`、`go_judge_url`、`go_judge_token`、`MqClient`、`build_http_client()`）。
  - `build_http_client()` 统一配置 `connect_timeout = 5s`、`timeout = 180s`，杜绝无超时 HTTP 挂起；同样接入 Ctrl-C / `SIGTERM` 优雅停机。
- **统一错误处理与脱敏**（[`backend/crates/rhenium-core/src/error.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/error.rs)）：
  - 抽出纯函数 `AppError::into_response_parts(self)`，通过单元测试验证：`AppError::Internal` 强制记录 `tracing::error!` 并返回脱敏文案 + `trace_id`，绝不泄露数据库凭证或内部堆栈；业务错误按语义正确映射到 `400/401/403/404/409/429/503` 并保留结构化 `details`。

### 4.7 工程治理、安全门禁与工具链路径修复

- **Lint 与供应链门禁**：
  - `backend/Cargo.toml` 强制 `unsafe_code = "forbid"`，并 `deny` `unwrap_used`、`expect_used`、`panic`、`todo`、`unimplemented`、`dbg_macro`、`await_holding_lock`、`disallowed_methods`。
  - `backend/clippy.toml` 限制函数行数（80）、认知复杂度（20）、参数数量（7），禁用 `std::env::{set_var,remove_var}`、`std::thread::sleep`、`std::process::exit`、`std::mem::{transmute,forget}`。
  - `backend/Cargo.lock` 升级 `serde_json 1.0.154 -> 1.0.157`（修复 `RUSTSEC-2026-0649` / `RUSTSEC-2026-0650`）、`pin-project-lite 0.2.18 -> 0.2.19`、`sha2 0.11.2 -> 0.11.3`，在 `backend/deny.toml` 零豁免前提下实现 `cargo deny` 与 `cargo audit` 全绿。
- **脚本工具链路径自动发现**：
  - 新增 [`scripts/lib/tool-path.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/lib/tool-path.sh)，提供 `rhenium_init_tool_path` 与 `rhenium_require_cargo`：在非登录 Shell、`make` 或精简 `HOME` 环境下自动回退 `getent passwd` 推导 `CARGO_HOME` / `RUSTUP_HOME` 并补齐 `PATH`，防止 `rustup` 误下载工具链；同步接入 `rhenium.sh`、`rust-check.sh`、`verify-contracts.sh`、`sync-contracts.sh`，并在 `Makefile` / `justfile` 新增 `fmt` 目标。

---

## 5. 涉及文件与职责清单

### 5.1 核心契约与基础设施 Crate（`backend/crates/`）

| 文件路径 | 核心职责 |
| --- | --- |
| [`backend/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/Cargo.toml) | Workspace 成员编排、共享依赖版本锁定、全局 Rust/Clippy 严格 lints 规则 |
| [`backend/Cargo.lock`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/Cargo.lock) | 依赖锁文件（已升级 `serde_json 1.0.157`、`pin-project-lite 0.2.19`、`sha2 0.11.3` 修复安全与 yanked 告警） |
| [`backend/clippy.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/clippy.toml) | 圈复杂度/行数/参数数阈值及禁用高危标准库方法清单 |
| [`backend/deny.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/deny.toml) | `cargo-deny` 漏洞库、许可证白名单、依赖源与重复版本策略（0 临时豁免） |
| [`backend/crates/rhenium-core/src/lib.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/lib.rs) | 导出核心错误、响应、强类型 ID 及内部/外部判题契约类型 |
| [`backend/crates/rhenium-core/src/judge.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/judge.rs) | `JudgeStatus` 强类型状态机、`InternalJudgeTask`、`InternalJudgeResult`、`JudgeResultState` 与 `JudgeTaskMessage` 契约隔离 |
| [`backend/crates/rhenium-core/src/error.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/error.rs) | 语义错误码 `ErrorCode`、`AppError` 响应映射、内部错误脱敏与单元测试 |
| [`backend/crates/rhenium-infra/src/config.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/config.rs) | 拆分的 `ApiConfig` 与 `JudgerConfig` 解析、默认值与 URL Scheme 校验 |
| [`backend/crates/rhenium-infra/src/db.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/db.rs) | `PgConfig` 连接池配置校验、Fail-Fast `connect()` 与 `db::ping()` |
| [`backend/crates/rhenium-infra/src/cache/keys.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/keys.rs) | 全局 `RedisKey` 注册表、`TtlPolicy`（固定/抖动/保活）与判题状态分层 TTL |
| [`backend/crates/rhenium-infra/src/cache/client.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/client.rs) | `CacheClient`、判题 FIFO `ZSet`、受限 `JudgeStatusCache`、Lua 单调 CAS、2s Singleflight 防脏读、损坏降级与 Token 续期 |
| [`backend/crates/rhenium-infra/src/cache/mod.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/mod.rs) | 导出 `CacheClient`、`JudgeStatusCache`、`RedisKey`、`TtlPolicy` |
| [`backend/crates/rhenium-infra/src/mq.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/mq.rs) | `MqConfig`、`MqClient`、`MqConsumer`、交换机/队列/死信拓扑声明、Publisher Confirm、持久化发布与独立消费通道手动 ACK |
| [`backend/crates/rhenium-submission/src/lib.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-submission/src/lib.rs) | 引用 `rhenium_core::JudgeTaskMessage` 维持提交域与 OpenAPI 契约兼容 |

### 5.2 应用服务入口（`backend/apps/`）

| 文件路径 | 核心职责 |
| --- | --- |
| [`backend/apps/rhenium-api/src/main.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-api/src/main.rs) | 加载 `ApiConfig`、Fail-Fast 装配 PG/Redis/MQ、构造 `AppState + FromRef`、挂载路由与优雅停机 + 连接池关闭 |
| [`backend/apps/rhenium-api/src/openapi.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-api/src/openapi.rs) | OpenAPI 文档注册，保持 `JudgeTaskMessage` 等导出契约稳定 |
| [`backend/apps/rhenium-judger/src/main.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-judger/src/main.rs) | 加载 `JudgerConfig`、Fail-Fast 连接 RabbitMQ、初始化有界超时 `reqwest::Client`（5s/180s）与 `Semaphore`、优雅停机 |

### 5.3 数据库迁移、脚本与部署配置

| 文件路径 | 核心职责 |
| --- | --- |
| [`db/migrations/0002_submission_judge_version.sql`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/db/migrations/0002_submission_judge_version.sql) | 为 `submission` 表新增 `judge_version BIGINT NOT NULL DEFAULT 1` |
| [`scripts/lib/db-migrate.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/lib/db-migrate.sh) / [`scripts/lib/db-migrate.ps1`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/lib/db-migrate.ps1) | 跨平台有序迁移执行器：8 锚点基线认领、数字序校验、单事务执行与 `schema_migrations` 记账 |
| [`scripts/tests/migration-bootstrap.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/tests/migration-bootstrap.sh) | 迁移脚本自动化行为测试（空库/存量基线/幂等/脏库拒绝/重复版本拒绝） |
| [`scripts/lib/tool-path.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/lib/tool-path.sh) | 跨 Shell 环境自动定位 `CARGO_HOME`/`RUSTUP_HOME`/`cargo`/`pnpm` |
| [`scripts/infra-up.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/infra-up.sh) / [`scripts/infra-up.ps1`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/infra-up.ps1) | 仅拉起基础中间件并调用有序迁移器初始化/增量升级数据库 |
| [`scripts/rhenium.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/rhenium.sh) / [`scripts/rhenium.ps1`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/rhenium.ps1) | 全栈开发管理脚本（集成有序迁移器与工具链路径发现） |
| [`scripts/rust-check.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/rust-check.sh) / [`scripts/rust-check.ps1`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/rust-check.ps1) | Rust 静态检查、全量测试、Clippy 与供应链审计封装 |
| [`scripts/verify-contracts.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/verify-contracts.sh) / [`scripts/sync-contracts.sh`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/scripts/sync-contracts.sh) | OpenAPI / `ts-rs` / 前端 `schema.d.ts` 契约只读校验与同步脚本 |
| [`Makefile`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/Makefile) / [`justfile`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/justfile) | 统一开发/检查入口，补齐 `fmt` / `fmt-check` / `check` / `openspec-check` |
| [`deploy/compose.dev.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.dev.yml) / [`deploy/compose.prod.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.prod.yml) | 对齐 `rhenium-api` 5 个连接池参数与 `AMQP_CONSUMER_PREFETCH`，隔离 `rhenium-judger` 依赖 |
| [`.env.example`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/.env.example) | 补充 API 连接池与共享 AMQP 预取默认配置示例 |

### 5.4 OpenSpec 规范与文档

| 文件路径 | 核心职责 |
| --- | --- |
| [`openspec/specs/database-migrations/spec.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/openspec/specs/database-migrations/spec.md) | 数据库有序迁移与 `schema_migrations` 规范 |
| [`openspec/specs/judge-cache-queue/spec.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/openspec/specs/judge-cache-queue/spec.md) | Redis 判题队列与受限状态缓存/CAS 规范 |
| [`openspec/specs/judge-messaging/spec.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/openspec/specs/judge-messaging/spec.md) | RabbitMQ 判题拓扑、发布确认、手动 ACK、死信与双版本内部载荷规范 |
| [`openspec/specs/service-configuration/spec.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/openspec/specs/service-configuration/spec.md) | `ApiConfig` 与 `JudgerConfig` 配置边界规范 |
| [`openspec/specs/service-startup/spec.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/openspec/specs/service-startup/spec.md) | API / Judger Fail-Fast 启动装配与 `/health` 语义规范 |
| [`openspec/changes/archive/2026-12-07-configure-core-infrastructure/`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/openspec/changes/archive/2026-12-07-configure-core-infrastructure/design.md) | 已归档的变更提案、设计、任务清单（15/15 完成）与增量规范 |
| [`docs/architecture.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/docs/architecture.md) / [`docs/guides/openspec-guide.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/docs/guides/openspec-guide.md) | 架构事实总览与 OpenSpec 协作指南 |

---

## 6. 验证结果与明确边界

### 已通过的验证门禁（基线 `8197408`）
- `make fmt-check` — 通过
- `make check` — 通过（47 个 Rust 单元测试全绿、前后端契约只读校验 `6/6` 零漂移、前端 `vp check` 与 `vp test` 全绿）
- `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings` — 0 告警通过
- `cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph all` — `advisories / bans / licenses / sources` 全部 `ok`
- `cargo audit --file backend/Cargo.lock` — 0 漏洞、0 警告
- `bash scripts/tests/migration-bootstrap.sh` — 迁移引导测试通过
- `make openspec-check` — `6/6` 主规范 + `1/1` 已归档变更严格校验通过

### 明确未涵盖 / 留待后续阶段的边界
1. **实际容器联调冒烟**：宿主机未开放无特权 Docker 联调验证，真实容器栈构建、迁移执行与端到端联通性由 Owner 在目标容器环境验证。
2. **PowerShell 语法解析**：当前 Linux 宿主机未安装 `pwsh`，`db-migrate.ps1` / `infra-up.ps1` / `rhenium.ps1` 经 Owner 同意跳过自动解析并在归档 `tasks.md` 中如实留痕。
3. **沙箱安全加固与判题主循环**：`go-judge` 的 `privileged: true` 与网络策略按要求原样保留，未进入生产放行；`rhenium-judger` 的 `judge.task` 消费循环、`go-judge` 实际调用与 `/internal/compile-*` 鉴权留待判题域业务阶段实现。
4. **认证鉴权与 OpenAPI 安全元数据**：Token 鉴权、路由管理、RBAC/`PolicyGuard` 与 OpenAPI Security Scheme 对齐按计划放在后续安全与认证阶段推进。
