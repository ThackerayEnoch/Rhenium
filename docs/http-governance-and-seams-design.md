# Rhenium API HTTP 入口治理、域路由 Seam 与 DB 事务底座设计文档

- **状态日期**：2026-12-08
- **覆盖范围**：步骤一（`Step1-Batch 1 + Step1-Batch 2`），衔接 [`docs/core-infrastructure-design.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/docs/core-infrastructure-design.md) 与 [`docs/common-base-design.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/docs/common-base-design.md)。
- **对应基线提交**：`5e4b7a0` — `feat(core,infra,api): add request context tracing, PG error/tx helpers, generic route seams, and HTTP governance`（19 个文件，+1385 / -53）。

---

## 1. 设计目标与 Deep Module 思路

本阶段聚焦在业务域编码前打通三组高 **Leverage** / 高 **Locality** 的 Deep Module，使业务 handler 只需面对极窄的 **Interface**，而无需在各个业务 crate 重复处理横切基础设施逻辑：

1. **业务域路由泛型状态 Seam**：消除原有 5 个业务 crate 路由硬编码 `Router<CacheClient>` 与 `main.rs` 降维注入的限制，按需以 `FromRef<S>` 暴露子状态，同时支持单测用最小 **Adapter** 装配。
2. **集中式 HTTP 入口治理与全链路 `trace_id` 贯通**：将请求标识净化、`trace_id` 作用域绑定、真实客户端 IP 解析、超时/请求体超限 JSON 信封统一、500 内部错误自动非阻塞写入 `SystemErrorLogger` 与白名单 CORS 全部收口于 `rhenium-api/src/http.rs`。
3. **PostgreSQL SQLSTATE 错误分类与安全事务模板**：将无外键架构下高频使用的唯一冲突识别与 `begin / commit / rollback` 生命周期收口进 `rhenium-infra/src/db.rs`。

---

## 2. 关键架构决策（Owner 确认：`1.A / 2.A / 3.A / 4.A`）

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| 域路由状态 Seam | 5 个业务 crate 统一导出泛型 `Router<S>` + 本域最小 `FromRef<S>` 约束 | 业务域不反向依赖 `rhenium-api`，主入口统一 `.with_state(app_state)` 一次装配，单测可用最小 Adapter 独立验证 |
| 真实客户端 IP 解析 | `ApiConfig.http.trust_proxy_headers`（`TRUST_PROXY_HEADERS`，默认 `true`） | 配合 Nginx 反代优先采信 `X-Real-IP` → `X-Forwarded-For` 首跳 → `ConnectInfo<SocketAddr>`；关闭时忽略代理头防直连伪造 IP |
| CORS 跨域策略 | `ApiConfig.http.cors_allowed_origins`（`CORS_ALLOWED_ORIGINS`，默认空=仅同源） | 严禁 `*` + `allow_credentials(true)`，仅对显式白名单源放行并暴露 `x-request-id` 响应头 |
| `trace_id` 与 500 落库联动 | `tokio::task_local!` (`CURRENT_TRACE_ID`) + 进程内私有 `InternalErrorDiagnostic` 响应扩展 | 业务 handler 继续写极简 `ApiResponse::ok(...)` / `AppError::internal(...)`，零签名侵入、零契约变化，自动实现请求头/日志/JSON/错误日志表四处 `trace_id` 同源且 500 敏感细节绝不外泄 |

---

## 3. HTTP 治理中间件流水线

```mermaid
flowchart LR
    Req["HTTP Request<br/>(x-request-id / X-Real-IP / Origin)"] --> ReqIdOuter["ensure_request_id_response_header<br/>(保障 CORS 预检等短路响应也有 x-request-id)"]
    ReqIdOuter --> Cors["CorsLayer (可选)<br/>仅 cors_allowed_origins 非空时挂载"]
    Cors --> Gov["governance_middleware<br/>1. resolve_request_id + extract_client_ip<br/>2. 注入 RequestContext + scope_trace_id + info_span<br/>3. timeout(HTTP_REQUEST_TIMEOUT_SECS) -> 408 JSON<br/>4. 413 改写为统一 JSON 信封<br/>5. 提取 InternalErrorDiagnostic -> SystemErrorLogger<br/>6. 回写响应头 x-request-id"]
    Gov --> Trace["TraceLayer::new_for_http()"]
    Trace --> BodyLimit["RequestBodyLimitLayer + DefaultBodyLimit<br/>(HTTP_MAX_BODY_BYTES, 默认 2 MiB)"]
    BodyLimit --> Routes["rhenium-api Router<br/>public_routes + protected_routes (auth_middleware)<br/>AppState (FromRef 6 子状态)"]
```

---

## 4. 分模块详细设计

### 4.1 全链路 `trace_id`、`RequestContext` 与 500 内部诊断标记（`rhenium-core`）

- [`backend/crates/rhenium-core/src/request_context.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/request_context.rs)：
  - `sanitize_request_id(raw)` 限制长度 `<= 64` 且仅允许 ASCII 字母数字与 `-_.:`；非法或缺失时由 `resolve_request_id` 生成 UUIDv7。
  - `scope_trace_id` / `current_trace_id` / `current_or_new_trace_id` 基于 `tokio::task_local!` 实现，并发任务交错调度严格隔离、互不串扰。
  - `RequestContext { trace_id, client_ip }` 实现 `FromRequestParts`（`Rejection = Infallible`），优先读中间件注入的扩展，单测无中间件时自动回退至 `current_or_new_trace_id()`。
- [`backend/crates/rhenium-core/src/response.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/response.rs) 与 [`backend/crates/rhenium-core/src/error.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/error.rs)：
  - `ApiResponse::{ok, ok_msg, empty}` 与 `AppError::into_response_parts` 统一使用 `current_or_new_trace_id()`。
  - 新增仅驻留进程内存的 `InternalErrorDiagnostic { trace_id, error_code, detail }`（不派生 `Serialize`/`ToSchema`/`TS`），仅在 `AppError::Internal` 转 HTTP 响应时写入 `Response::extensions`，客户端只收到脱敏 JSON 信封；`AppError::Business` 不挂接该标记。

### 4.2 PostgreSQL SQLSTATE 分类与安全事务模板（`rhenium-infra/src/db.rs`）

- [`backend/crates/rhenium-infra/src/db.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/db.rs)：
  - `PgErrorKind` 覆盖 6 类数据库错误：`UniqueViolation { constraint }`（`23505`）、`CheckViolation { constraint }`（`23514`）、`NotNullViolation { column }`（`23502`）、`InvalidTextRepresentation`（`22P02`）、`SerializationOrDeadlock`（`40001`/`40P01`）、`Other`。
  - 提供纯函数 `classify_pg_code`、`classify_sqlx_error`、`is_unique_violation` / `is_unique_violation_kind` 与 `map_db_error`。
  - 提供 `in_transaction(&pool, |tx| Box::pin(async move { ... }))` 及内部可测 `run_transaction_lifecycle`：成功则 `commit`，业务返回 `Err` 时必然执行 `rollback`（回滚失败仅告警且绝不覆盖原业务错误）。

### 4.3 5 个业务域泛型 `FromRef<S>` 路由 Seam

| 业务域 crate | 路由函数 | 声明的最小 `FromRef<S>` 子状态约束 |
| --- | --- | --- |
| [`rhenium-user`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-user/src/lib.rs) | `public_routes<S>()` | `PgPool`, `CacheClient`（附 `MinimalAdapter` 编译单测） |
| [`rhenium-problem`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-problem/src/lib.rs) | `public_routes<S>()` | `PgPool`, `CacheClient`, `StoragePaths` |
| [`rhenium-contest`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-contest/src/lib.rs) | `public_routes<S>()` | `PgPool`, `CacheClient`, `StoragePaths` |
| [`rhenium-submission`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-submission/src/lib.rs) | `protected_routes<S>()` | `PgPool`, `CacheClient`, `MqClient` |
| [`rhenium-monitor`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-monitor/src/lib.rs) | `admin_routes<S>()` | `PgPool`, `CacheClient` |

### 4.4 `HttpConfig` 与 `rhenium-api` 入口治理装配

- [`backend/crates/rhenium-infra/src/config.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/config.rs)：在 `ApiConfig` 新增 `http: HttpConfig`（`TRUST_PROXY_HEADERS=true`、`CORS_ALLOWED_ORIGINS=""`、`HTTP_REQUEST_TIMEOUT_SECS=30`、`HTTP_MAX_BODY_BYTES=2097152`），严格拒绝非法布尔、通配符 `*`/带路径源、非正超时与非正 Body 上限；同步透传至 [`.env.example`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/.env.example) 与 [`deploy/compose.dev.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.dev.yml) / [`deploy/compose.prod.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.prod.yml) 的 `rhenium-api` 环境（`rhenium-judger` 与 `go-judge` 零改动）。
- [`backend/crates/rhenium-infra/src/error_log.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/error_log.rs)：开放 `pub fn spawn_with_sink`，允许 HTTP 集成测试注入内存 sink Adapter 验证真实 500 链路入库。
- [`backend/apps/rhenium-api/src/http.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-api/src/http.rs) 与 [`backend/apps/rhenium-api/src/main.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-api/src/main.rs)：
  - `build_router(app_state, &config.http)` 统一装配业务域路由与 `apply_http_governance`；
  - `axum::serve` 切换为 `app.into_make_service_with_connect_info::<SocketAddr>()` 提供对端地址；
  - 所有 `SystemErrorLogger` clone 全部收敛于 `app` 内，确保停机时 `axum::serve` 释放 sender → `error_log_worker.shutdown(5s)` 排空 → `pool.close()` 顺序无泄漏。

---

## 5. 已通过验证门禁（基线 `5e4b7a0`）

- `/code-review` 双轴并行审查（Standards + Spec）：Standards 轴 0 项硬违规，Spec 轴 0 项生产缺陷；
- `make fmt-check` — 通过；
- `cargo test -p rhenium-core --locked`（22 通过）/ `--features sqlx --locked`（24 通过）；
- `make check` — 通过（全 workspace **100 个 Rust 单测**含 API 11 个 `oneshot` 集成测试、契约校验 6/6 零漂移、前端 `vp check` & `vp test` 1/1）；
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` — 0 告警；
- `cargo deny check all`（0 豁免）与 `cargo audit`（378 依赖 0 漏洞 0 告警）— 全绿；
- `docker compose -f deploy/compose.{dev,prod}.yml config --quiet` 与 `make openspec-check` — 均通过。
