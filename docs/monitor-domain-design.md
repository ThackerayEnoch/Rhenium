# Rhenium 监控域（可观测性、卡死看门狗与审计日志）设计文档

- **状态日期**：2026-12-15
- **覆盖范围**：步骤七 —— 归档 OpenSpec 变更 `2026-12-15-implement-monitor-domain`（基础设施健康探测、统一仪表盘概览、卡死提交看门狗、系统异常与操作审计日志查询/处置）。
- **衔接前置设计文档**：[`docs/contest-domain-design.md`](contest-domain-design.md)、[`docs/problem-domain-design.md`](problem-domain-design.md)、[`docs/auth-rbac-and-config-design.md`](auth-rbac-and-config-design.md)。
- **对应基线提交**：`e469853` — `feat(monitor,infra,api): implement monitor observability, stuck watchdog, and audit logs`（60 个文件，+6237 / -102）。

> **事实口径**：本文所有符号、SQL、常量与验证数字均以 `e469853` 提交快照为准，可用 `git show e469853:<path>` 复核。

---

## 1. 架构边界与增量定位

### 1.1 与步骤 6.5 的对照

| 维度 | 步骤 6.5（`69805e6`） | 监控域（`e469853`） |
| --- | --- | --- |
| OpenAPI 路径 / 操作 | 80 / 101 | **87 / 108**（-1 `ping`，+8 监控端点） |
| OpenAPI schema | 196 | **226** |
| RBAC 权限码 | 37 | **38**（新增 `monitor:manage`） |
| 数据库迁移 | `0002_submission_judge_version` | **`0003_submission_intermediate_idx`** |
| 新增错误码 | — | `ErrorLogNotFound`（404） |
| 新增第三方依赖 | — | **0**（全部复用既有 workspace 依赖） |

移除项：`GET /api/admin/monitor/ping` 与 `ping_monitor` 彻底删除，`admin_monitor` 档位从占位路由升级为 8 个生产端点。

### 1.2 五个垂直切片

```
backend/crates/rhenium-monitor/src/        # 20 个源文件（另有 Cargo.toml 与 1 个黑盒测试），最大 system/service.rs 303 行
├── lib.rs              # MonitorRuntime、admin_routes（monitor:view 路由层）、require_manage 助手
├── system/             # dto、service（并发探测 + Redis INFO 解析 + Judger 解析）、service_tests
├── overview/           # dto、service（tz 窗口 + 缓存）、queries（汇总 / 24h 趋势 / 活跃竞赛）
├── stuck/              # dto、service（updated_at 陈旧判定 + Redis 新鲜度过滤）
├── errors/             # dto、mod（路由）、service（列表/详情）、resolve（单条/批量处置）、validation
└── operation_logs/     # dto、service（游标分页 + username 联表）
```

`errors/` 把"只读查询"（`service`）、"写处置"（`resolve`）与"输入归一化"（`validation`）分开，使 `monitor:manage` 的写路径成为可单独审阅的小文件。

### 1.3 `FromRef` 窄子状态边界

`admin_routes<S>()`（`lib.rs:56`）声明 7 个子状态，缺一即编译失败：

| 子状态 | 用途 |
| --- | --- |
| `PgPool` | 全部 SQL 查询 |
| `CacheClient` | Redis 探活、`INFO`、批量 `MGET` 判题进度 |
| `MqClient` | AMQP 被动队列探查 |
| `StoragePaths` | 本地磁盘用量 |
| `SessionStore` | 概览的在线会话数 |
| `ApiMetrics` | 进程内请求/错误/延迟指标 |
| `MonitorRuntime` | Judger 列表、2s 超时 HTTP 客户端、三级 `moka` 缓存、探测并发许可 |

### 1.4 `rhenium-infra` 的四项观测接缝

| 接缝 | 位置 | 关键约束 |
| --- | --- | --- |
| `ApiMetrics` | `metrics.rs`（262 行） | 无锁：`AtomicU64` 累计计数 + 5 槽 60s 环形缓冲（槽位取**单调分钟** `started_at.elapsed().as_secs() / 60 + 1`，不用墙钟，避免 NTP 回拨把写入打到未来槽并丢弃 5 分钟统计），全程 `Relaxed`/`compare_exchange`，零 mutex、零 `.await` |
| `MqClient::inspect_queues` | `mq.rs` | 每队列**独立临时 channel** 做被动 `queue_declare`，3s 总截止；**绝不触碰 `publish_channel`** |
| `CacheClient::{get_submission_statuses, redis_info_sections}` | `cache/client.rs` | 前者空切片短路、非空走单次 `MGET`；后者 `INFO <sections>` 带 3s 超时；两者均不产生 `KEYS *` |
| `StoragePaths::measure_usage` | `storage.rs` | 纯同步函数（仅在 `spawn_blocking` 中调用），`symlink_metadata` 不跟随符号链接，深度 > 16 或访问条目 >= 100,000 即停止并置 `truncated = true`，零 `unsafe` |

### 1.5 关键符号锚点

| 符号 | 位置 | 作用 |
| --- | --- | --- |
| `MonitorRuntime::new` | `rhenium-monitor/src/lib.rs:29` | 2s 超时/禁重定向 HTTP 客户端 + 三级 `moka` 缓存 + `Semaphore(8)` |
| `admin_routes` | `rhenium-monitor/src/lib.rs:56` | 8 路由装配，外层 `monitor:view` |
| `require_manage` | `rhenium-monitor/src/lib.rs:79` | handler 层 `monitor:manage` 二次校验 |
| `filter_fresh` | `stuck/service.rs:20` | 纯逻辑：版本匹配 + 新鲜度排除、`max(db, cache)` 计算 `stuck_secs` |
| `count_stuck` | `stuck/service.rs:45` | 概览卡死计数，候选 <= 200 才做 `MGET` 交叉校验 |
| `normalize_batch` | `errors/validation.rs:5` | 互斥/非空作用域/白名单归一化 |
| `resolve` / `resolve_batch` | `errors/resolve.rs:37` / `errors/resolve.rs:99` | 事务 + `operation_log` + RFC3339 `before` |
| `probe_judger` | `system/service.rs:242` | 许可前置（243 行取许可、244 行才计时）、凭据剥离、64 KiB 上限、固定错误文案 |
| `ApiMetrics::record` | `rhenium-infra/src/metrics.rs:73` | 无锁计数与 5 槽环形缓冲 |
| `inspect_queues` | `rhenium-infra/src/mq.rs:123` | 每队列独立临时 channel，3s 总截止 |
| `get_submission_statuses` | `rhenium-infra/src/cache/client.rs:383` | 单次 `MGET` 批量读判题进度 |
| `measure_usage` | `rhenium-infra/src/storage.rs:138` | 符号链接跳过 + 双上限遍历 |

---

## 2. 核心架构决策汇总表

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| 读写权限分离 | `admin_monitor` 档外层挂 `require_auth` + `monitor:view`；`errors` 的两个写端点在内层再挂 `require_permission_middleware(monitor:manage)`，handler 里还有一次 `require_manage()` 双保险 | 监控面板的价值在于"人人可看"，但"把异常标记为已处理"会改变审计事实，必须单独授权。内层 `route_layer` 在 `PgPool` 提取前生效，只读观众连数据库连接都拿不到 |
| 无锁 `ApiMetrics` | 累计计数 + 5 槽环形缓冲表达"滚动 5 分钟"，槽位切换用 `compare_exchange`；启动时间取 `Instant`，`uptime_secs` 由 `started_at.elapsed()` 推导 | 每个请求都过一次计数器，任何锁都会成为热点；用 `Instant` 而非墙钟时间计算 uptime，避免 NTP 回拨导致运行时长跳变甚至负值 |
| AMQP 独立临时 channel | `inspect_queues` 对 4 条拓扑队列（`judge.task`/`judge.result`/两张 DLQ）各自 `create_channel()` → 被动 `queue_declare` → 关闭，整体 3s 截止 | AMQP 通道在 404 NOT_FOUND 时会被 broker 关闭；若在共享 `publish_channel` 上探测，一次队列缺失就会拖垮判题投递。独立通道把"探测失败"限制在探测自身 |
| 磁盘用量安全遍历 | `measure_usage` 只统计 `judge/testcase` 与 `upload`，跳过符号链接、缺失目录静默跳过、深度/条目双上限、`truncated` 如实上报；结果进 30s `moka` 缓存 | 目录遍历是典型的阻塞与逃逸风险点：不跟随符号链接防越出 `DATA_DIR`，双上限防超大目录打满 CPU；30s 缓存让"打开面板"不会每次都扫盘 |
| Judger 探活隔离 | `Semaphore(8)` 许可在计时与 2s 超时**之外**获取；URL 先做 scheme/host 校验并剥离 username/password/query/fragment；`reqwest` 客户端 `connect_timeout(2s)`、`timeout(2s)`、`Policy::none()` 禁重定向；响应最多读 64 KiB（65,536 字节）；失败统一返回 `"judger probe failed"` | 许可若计入超时，排队等待会把"节点慢"误报成"节点挂"；剥离凭据与查询串、禁重定向、限长读取同时防 SSRF 与敏感信息回显；固定错误文案保证不把内部栈或 DSN 泄露给前端 |
| 卡死判定基于 `updated_at` + Redis 交叉校验 | SQL 用 `status IN (5,6,7) AND updated_at < NOW() - make_interval(secs => $1)`（**从不使用 `created_at`**）；候选集单次 `MGET` 读 `JudgeStatusCache`，仅当 `submission_judge_version` 相同且 `now - cached.updated_at < threshold` 时排除；版本不匹配或 Redis 不可用时退回数据库时间戳 | 重判会刷新 `updated_at` 并递增 `judge_version`，因此"多天前创建、今天重判"的提交不会被误判；`created_at` 会把长跑测试点误报为卡死；Redis 失败时宁可多报也不让端点报错（可用性优先，且日志留痕） |
| 批量处置的作用域守卫 | `normalize_batch`：`ids` 去重后必须 `1..=500` 且全部 `> 0`，并**禁止**与 `service`/`level`/`error_code`/`before` 混用；无 `ids` 时至少给一个过滤条件；`service ∈ {api,judger}`、`level ∈ {WARN,ERROR,FATAL}` 白名单；审计 `before` 以 RFC3339 序列化 | 批量更新最容易演变成"误伤全表"：无作用域的全局更新被显式拒绝；混用两种寻址方式会让"实际影响范围"无法在审计里还原，因此直接 400。审计里记录 `mode`/`ids_count`/`filters`/`affected_count`，事后可复盘 |

---

## 3. 8 个端点契约与权限/缓存矩阵

全部位于 `/api/admin/monitor`，外层统一 `require_auth` + `monitor:view`；8 个端点均带显式 `operationId`，便于前端生成稳定客户端。

| # | 方法 | 路径 | operationId | 写权限 | 缓存 / 关键实现 | 错误码 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | GET | `/system` | `monitor_system_health` | — | `system_cache` 5s；`tokio::join!` 并发 5 探测（PG / Redis / RabbitMQ / Storage / Judgers）；单点失败仅降级该组件 | 始终 200 |
| 2 | GET | `/overview?tz_offset_mins=` | `monitor_overview` | — | `overview_cache` 按 `tz_offset_mins` 5s；在线会话数取 `SessionStore`（Redis 不可用则 warn 后置 0） | `VALIDATION_FAILED`（offset 越界） |
| 3 | GET | `/stuck-submissions?threshold_secs=&limit=` | `monitor_stuck_submissions` | — | 无缓存；`threshold_secs` 30..=86400（默认 300）、`limit` 1..=200（默认 50） | `VALIDATION_FAILED` |
| 4 | GET | `/errors` | `monitor_list_errors` | — | 游标 `id DESC`、`size` 1..=100（默认 20）；列表**不返回** `detail`（32KB 大字段）；返回 `unresolved_count` | `VALIDATION_FAILED` |
| 5 | GET | `/errors/{id}` | `monitor_error_detail` | — | 返回完整 `detail` + `context` | `VALIDATION_FAILED` / `ERROR_LOG_NOT_FOUND`(404) |
| 6 | PATCH | `/errors/{id}/resolve` | `monitor_resolve_error` | `monitor:manage` | 事务：`UPDATE ... RETURNING` + `operation_log`；`id > 0` | `PERM_FORBIDDEN`(403) / `VALIDATION_FAILED` / `ERROR_LOG_NOT_FOUND` |
| 7 | POST | `/errors/resolve-batch` | `monitor_resolve_error_batch` | `monitor:manage` | 事务：`is_resolved IS DISTINCT FROM $1` 只计实际变更 + 单条 `operation_log`（含 `mode`/`filters`/`affected_count`） | `PERM_FORBIDDEN`(403) / `VALIDATION_FAILED` |
| 8 | GET | `/operation-logs` | `monitor_operation_logs` | — | 游标 `id DESC`、`size` 1..=100；`LEFT JOIN user_account` 补 `username` | `VALIDATION_FAILED` |

### 3.1 数据来源与归属

| 表 / 资源 | 本域角色 | 说明 |
| --- | --- | --- |
| `system_error_log` | 读 + 写 `is_resolved` | 列表/详情只读；处置写 |
| `operation_log` | 读（`/operation-logs`）+ 写（处置审计） | 本域首次提供读取端点 |
| `submission` | 只读 | 概览统计、卡死候选、活跃竞赛待判数 |
| `contest` / `contest_clarification_thread` | 只读 | 活跃竞赛与未读答疑汇总 |
| `problem` / `user_account` / `language` | 只读 | 展示字段联表 |
| PostgreSQL 系统视图 | 只读 | `pg_stat_activity`、`pg_stat_database`、`pg_database_size`、`SHOW max_connections` |
| Redis | 只读 | `PING`、`INFO server memory clients`、批量 `MGET` 判题进度、在线会话数 |
| RabbitMQ | 被动探查 | 4 条队列的 `messages` / `consumers` |
| 本地磁盘 | 只读统计 | `judge/testcase` + `upload` 字节与文件数 |

### 3.2 系统探测的并发与降级

```mermaid
flowchart TD
    Req["GET /api/admin/monitor/system"] --> Cache{"system_cache 命中（5s）"}
    Cache -->|"命中"| Ret["直接返回快照"]
    Cache -->|"未命中"| Join["tokio::join! 并发 5 路探测"]
    Join --> PG["PostgreSQL<br/>SELECT 1 延迟 + pg_stat_activity<br/>+ max_connections + 库大小 + 事务/命中率<br/>3s 超时"]
    Join --> RD["Redis<br/>PING 延迟 + INFO server memory clients<br/>纯函数解析，3s 超时"]
    Join --> MQ["RabbitMQ<br/>独立临时 channel 被动 declare 4 条队列<br/>3s 总截止"]
    Join --> ST["Storage<br/>spawn_blocking 遍历 + 30s 缓存"]
    Join --> JD["Judgers（Vec）<br/>Semaphore(8) 许可 → 2s 总超时<br/>/health + /metrics/system，响应 ≤ 64 KiB"]
    PG --> Merge["组装 SystemHealthDto"]
    RD --> Merge
    MQ --> Merge
    ST --> Merge
    JD --> Merge
    Merge --> Deg{"任一路失败?"}
    Deg -->|"是"| Partial["仅该组件 healthy=false / reachable=false<br/>附固定脱敏摘要"]
    Deg -->|"否"| AllOk["全部健康"]
    Partial --> Ret2["HTTP 200 返回"]
    AllOk --> Ret2
```

降级语义：`rhenium-judger` 在步骤八之前可能长期离线，`/system` 与 `/overview` 仍必须 200；每路探测内部自行捕获错误，只有"整个查询失败"才会冒泡成 5xx。

### 3.3 概览数据构成

`GET /api/admin/monitor/overview` 一次返回 5 个区块，全部按 `tz_offset_mins` 对齐到"当地今天"：

| 区块 | 字段 | 说明 |
| --- | --- | --- |
| `summary` | `total_users`、`online_users`、`total_problems`、`public_problems`、`active_contest_count`、`today_submissions`、`today_accepted`、`total_submissions`、`total_accepted`、`stuck_count`、`unresolved_error_count`、`pending_queue_length`、`online_judgers`、`total_judgers` | 共 14 项；`online_users` 来自 `SessionStore::count_online_sessions`（Redis 不可用则 warn 后置 0）；`pending_queue_length` 为 `Option<u32>`，队列不可达时为 `None` 而非 0，避免把"未知"误报成"空闲" |
| `today_verdicts` | 13 个 `JudgeStatus` 变体：accepted / wrong_answer / time_limit_exceeded / memory_limit_exceeded / runtime_error / compile_error / presentation_error / system_error / submitted_failed / cancelled / pending / compiling / judging | 固定 13 个字段（不是动态 map），前端无需做键存在性判断 |
| `today_languages` | `language_id`、`language_name`、`submission_count`、`accepted_count` | 按 `submission_count DESC, language_id ASC` 排序 |
| `hourly_trend` | `hour_start`、`submissions`、`accepted`、`system_errors` | 由 PostgreSQL `generate_series` 补齐，**恰好 24 条**并按时间升序，无提交的小时补零（`system_errors` 计 `status IN (4, 10)`） |
| `active_contests` | `contest_id`、`title`、`end_time`、`remaining_secs`、`pending_submissions`、`unread_clarifications` | 条件为 `is_visible = TRUE AND start_time <= NOW() AND end_time > NOW()`，按 `end_time ASC` 排序、上限 20；待判数计 `status IN (5,6,7)`，未读答疑取 `SUM(admin_unread_count)`；用单条 SQL 的 `LEFT JOIN` 子查询聚合，无 N+1 |

---

## 4. 验证基线与已知边界

### 4.1 实测门禁（`e469853`）

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `cargo test --workspace --locked` | **280 passed / 0 failed / 6 ignored** | 本次在 `git archive e469853` 纯净副本离线复跑 |
| 契约侧 ts-rs 导出 | 4 个 `#[ts(export)]` 类型 | `verify-contracts.sh` 会在 `make check` 中追加这 4 条，故 `make check` 的总数高于裸 workspace 数 |
| `make fmt-check` | 通过 | 同一副本 `cargo fmt --all -- --check` 通过 |
| 契约一致性 | 6/6 零漂移 | 归档验收记录 |
| 前端 | `vp check` + `vp test` 通过（归档记为 2/4） | 归档验收记录 |
| OpenAPI | **87 paths / 108 operations / 226 schemas / 0 悬空 `$ref`**；8 个 `monitor_*` operationId 齐全；`/api/admin/monitor/ping` 已移除 | 本次解析已提交 `contracts/openapi.json` 复核 |
| OpenSpec | `make openspec-validate` **27/27**、`make openspec-archived` **10/10** | 快照含 27 个主规格与 10 个归档目录 |
| 离线 `cargo deny` / `cargo audit` | 通过；`backend/Cargo.lock` 无新包名（仅 `rhenium-monitor` 边列表变化：+9 / -1 行） | 本次以两个快照的 lockfile 包名集合做差集确认 |
| 宿主机真实联调 | `live_e2e` 1/1 通过（5.97s）+ 8 端点实时冒烟 100% 通过 | 归档验收记录（需要在有 PostgreSQL/Redis/RabbitMQ 的宿主机执行） |

### 4.2 已知边界（不得表述为已解决）

1. **6 条 `#[ignore]` 测试**：5 条为 `rhenium-user` 的 `sysadmin_lock_tests.rs`（需一次性 `DATABASE_URL`），1 条为步骤 6.5 新增的 `backend/apps/rhenium-api/tests/live_e2e.rs` 集成用例（需 live PostgreSQL/Redis/RabbitMQ；本阶段同步了其中"迁移清单含 `0003`"与"OpenAPI 108 operations"两处基线断言）；离线环境不会执行它们。
2. **离线环境未跑真实 PG/Redis/RabbitMQ**：本阶段离线验证覆盖纯逻辑（Redis INFO 解析、Judger 解析、卡死新鲜度过滤、批量归一化、24h 桶补齐）与 `oneshot` 路由守卫；数据库/队列的真实负载行为依赖上表最后一行的宿主机联调。
3. **步骤八之前 Judger 恒为离线**：`/system` 的 judger 项会长期 `reachable = false`，这是**预期降级**而非缺陷；`judgers` 用 `Vec` 表达，为多节点预留接缝。
4. **历史契约债务：9 组重复 `operationId`**：本次只保证 8 个监控端点有稳定 ID；全仓 108 个操作中仍有 9 组既有重名（如 `create` 出现 6 次、`update` 7 次），需在前端阶段 1 之前单独治理——本文不掩盖该债务。
5. **`go-judge` 隔离仍是发布阻断项**：`privileged: true` 与开发栈 `5050:5050`、`rhenium-judger` `/internal/compile-*` 未鉴权均未在本阶段变更；监控能"看见"这些风险，但不等于已修复。
6. **概览与卡死计数是只读快照**：`stuck_count` 与 `/stuck-submissions` 在候选数 <= 200 时做 Redis 交叉校验，超过 200 时直接返回数据库计数（不逐条 `MGET`），因此超大积压场景下两者可能短暂不一致。

---

## 5. 步骤八（判题域）接入清单

监控域刻意把"未来扩展"做成了数据形状而不是代码分支，步骤八落地时应沿这些接缝接入：

1. **多节点 Judger**：`MonitorRuntime.judger_urls` 已是 `Vec<String>`，`rhenium-api` 当前只塞入 `vec![config.judger_internal_url]`。新增节点只需改为多元素数组，`/system` 的 `judgers` 会自动并发探测并逐节点降级，无需改 `rhenium-monitor` 代码。
2. **节点指标字段**：`parse_judger_metrics` 已按容错方式读取 `available_sandbox_permits`，并在存在时透传 `max_concurrency`、`cpu_percent`、`memory_used_mb`、`uptime_secs`。步骤八让 `rhenium-judger` 的 `/metrics/system` 输出这些字段即可，旧节点不会因缺字段而报错。
3. **判题进度写入约定**：卡死看门狗依赖 `RedisKey::SubmissionStatus(id)` 中的 `JudgeStatusCache{submission_judge_version, updated_at}`。判题机每次状态推进都必须刷新该缓存并带上与数据库一致的版本号，否则"活跃提交"会被误判为卡死。
4. **`judge_version` 语义**：`submission_judge_version` 与 `problem.judge_version` 是两套独立版本；重判会同时刷新 `submission.updated_at` 与 `submission_judge_version`，监控侧据此排除"刚被重判的历史提交"。
5. **队列命名不可漂移**：`inspect_queues` 探测的四条队列名（`judge.task`、`judge.result`、`judge.task.dlq`、`judge.result.dlq`）与 `rhenium-infra::mq` 的拓扑常量同源；步骤八若调整拓扑，必须同步更新监控侧的队列清单，否则面板会显示"队列不存在"。
6. **`go-judge` 隔离仍须独立评审**：监控能暴露 `privileged: true` 与 `5050:5050` 这类配置风险，但修复属于部署与沙箱评审范围，不是监控域职责。
