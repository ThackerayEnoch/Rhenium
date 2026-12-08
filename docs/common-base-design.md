# Rhenium 跨业务域公共编码基座技术设计文档

- **状态日期**：2026-12-07
- **覆盖范围**：跨业务域公共编码基座建设（`Base-Batch 1 ~ 4`），衔接第一阶段核心基础设施（参见 [`docs/core-infrastructure-design.md`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/docs/core-infrastructure-design.md)）。
- **对应基线提交**：`d8a70de` — `feat(core,infra,api): build cross-domain common base with UTC time, ID SQLx, pagination, Redis locks, storage guards, and async error logger`（23 个文件，+1956 / -11）。

---

## 1. 设计背景与目标

在进入用户、题库、比赛、提交与判题等具体业务域之前，各业务域存在一批高复用的横切基础能力：UTC 时间与强类型主键的 PostgreSQL 编解码、页码/游标分页与搜索输入防护、定时任务与榜单并发互斥的 Redis 分布式锁、安全的文件上传/测试数据解压防护，以及不阻塞主请求链路的系统异常入库能力。

本阶段目标是将这些横切能力沉淀为**高内聚、低接口面、可离线单测、零外部契约漂移、供应链零豁免**的公共基座，让后续 6 个业务 crate 无需各自重复造轮子。

---

## 2. 关键架构决策总览

| 决策项 | 最终方案 | 设计理由与背景 |
| --- | --- | --- |
| 时间库选型 | 采用 `time 0.3` + `rhenium-core` 强类型 `UtcDateTime(OffsetDateTime)` newtype | 原候选 `chrono` 触发 `RUSTSEC-2026-0543`（全版本 `unmaintained`）阻断 `cargo deny`；实测当前锁定 `sqlx 0.9.1` 与 `utoipa 5.5.0` 均原生支持 `time`（不支持 `jiff`），通过 newtype 标注 `#[ts(type = "string")]` 与强制 UTC 归一化即可在 0 豁免前提下全链路贯通 |
| 领域 ID 的数据库适配 | 在 `rhenium-core` 新增可选 `sqlx` feature（默认关闭），由 `rhenium-infra` 与 4 个 DB 业务域显式开启 | 保持 `rhenium-core` 默认构建为纯无 IO 核心库，同时让 `UserId` 等 6 个主键支持 `sqlx` 的 `INT8` 编解码与数组绑定（`ANY($1)`），并顺带修复旧版反序列化接受负数的不变量缺口 |
| 契约边界控制 | 新增分页/时间类型派生 `ToSchema`/`TS` 但暂不标 `#[ts(export)]` | 保持现有 `contracts/openapi.json`、`contracts/ts/` 与前端 `schema.d.ts` 零漂移，待真实 HTTP 端点引用后再经 `make sync-contracts` 统一导出 |
| Redis 分布式锁安全边界 | 复用 `RedisKey` 注册表并新增 `is_lock_key()` 白名单校验 + Lua 原子归属校验释放/续期 | 杜绝调用方误将业务缓存键（如登录 Token）当作锁键覆写；杜绝锁过期后误删他人持有的锁 |
| 文件存储与图片校验 | 新增 `DATA_DIR`（默认 `/data/rhenium`）与零新增依赖的 `storage.rs`，补齐 `webp` 魔数/MIME 支持 | 复用 Compose 已有共享卷 `/data/rhenium`，修复旧版 `Distributed-OnlineJudge-master` 遗漏 `webp` 的问题，同时前置消除路径穿越、符号链接与 Zip-Slip 风险 |
| 系统错误日志落库方式 | 有界 `tokio::sync::mpsc::channel(1024)` + `try_send` 非阻塞入队 + 后台 Worker 参数化写库 + 停机 5s 排空 | 防止数据库抖动反压拖垮 HTTP 热路径；保障停机时先排空日志队列再关闭 `PgPool` |

---

## 3. 公共基座模块全景

```mermaid
flowchart LR
    subgraph Core["rhenium-core (默认无 IO，可选 sqlx feature)"]
        Types["types.rs<br/>UtcDateTime (time 0.3)<br/>6 个正整数领域 ID + PG INT8/Array"]
        Page["pagination.rs + response.rs<br/>PageQuery / NormalizedPage / PageData<br/>CursorPageQuery / CursorPageData<br/>normalize_search_keyword"]
    end

    subgraph Infra["rhenium-infra"]
        Lock["cache/keys.rs + cache/lock.rs<br/>锁键白名单 + SET NX PX<br/>LockLease + Lua release/renew<br/>try_with_lock"]
        Storage["config.rs (DATA_DIR) + storage.rs<br/>StoragePaths / UploadCategory<br/>文件名白名单 / 符号链接拒止<br/>Zip-Slip / 10MB 图片魔数+MIME"]
        ErrLog["error_log.rs<br/>ErrorService / ErrorLevel<br/>SystemErrorRecord UTF-8 安全截断<br/>mpsc(1024) 非阻塞 + Worker 排空"]
    end

    subgraph Api["rhenium-api"]
        State["AppState + FromRef<br/>PgPool / CacheClient / MqClient<br/>StoragePaths / SystemErrorLogger"]
        Shutdown["Graceful Shutdown<br/>1. axum::serve 结束释放 sender<br/>2. error_log_worker.shutdown(5s)<br/>3. pool.close()"]
    end

    Core --> Infra
    Infra --> Api
    Lock -->|Lua 原子脚本| Redis["Redis 7"]
    ErrLog -->|参数化 SQL JSONB| PG["PostgreSQL 16<br/>system_error_log"]
    Storage -->|共享卷 /data/rhenium| FS["Shared Volume"]
```

---

## 4. 分模块详细设计

### 4.1 强类型 UTC 时间与领域 ID 适配

- **实现位置**：[`backend/crates/rhenium-core/src/types.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/types.rs)、[`backend/crates/rhenium-core/src/lib.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/lib.rs)
- **`UtcDateTime`**：
  - 内部封装 `time::OffsetDateTime`，在 `now()`、`from_offset()`、`From<OffsetDateTime>`、Serde `Deserialize`（RFC3339）与 `sqlx::Decode` 五个入口全部强制归一化至 `UtcOffset::UTC`（例如 `2026-01-02T11:04:05+08:00` 会自动归一为 `2026-01-02T03:04:05Z`）。
  - 标注 `#[schema(value_type = String, format = DateTime)]` 与 `#[ts(type = "string")]`，配合 `time::serde::rfc3339` 序列化为标准 UTC RFC3339 字符串。
  - 在 `#[cfg(feature = "sqlx")]` 下委托 `time::OffsetDateTime` 实现 `Type<Postgres>`、`PgHasArrayType`、`Encode`、`Decode`，直接映射 PostgreSQL `TIMESTAMPTZ`。
- **6 个领域主键 ID（`UserId` / `ProblemId` / `ContestId` / `SubmissionId` / `NoticeId` / `IssueId`）**：
  - **修复反序列化不变量缺口**：原实现直接委托 `NonZeroI64::deserialize` 会误接收负数（如 `-1`）；现先反序列化为 `i64` 并经 `Self::new(raw)` 强制要求 `> 0`。
  - 补齐 `TryFrom<i64>` 与 `From<$name> for i64`。
  - 在 `#[cfg(feature = "sqlx")]` 下实现 `Type<Postgres>`（`INT8`）、`PgHasArrayType`（支持 `ANY($1)` 批量查询）、`Encode` 与 `Decode`（通过 `decode_from_i64` 拒绝数据库中 `<= 0` 的非法值）。
- **特性装配**：`rhenium-core` 默认 `default = []`、`sqlx = ["dep:sqlx"]`；`rhenium-infra`、`rhenium-user`、`rhenium-problem`、`rhenium-contest`、`rhenium-submission` 显式启用 `rhenium-core = { workspace = true, features = ["sqlx"] }`。

### 4.2 统一页码分页、游标分页与搜索关键词校验

- **实现位置**：[`backend/crates/rhenium-core/src/pagination.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/pagination.rs)、[`backend/crates/rhenium-core/src/response.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/response.rs)
- **页码分页**：
  - `PageQuery`（默认 `page = 1`、`page_size = 20`，上限 `MAX_PAGE_SIZE = 100`）；
  - `PageQuery::validate(self) -> AppResult<NormalizedPage>`：拒绝 `page == 0`、`page_size == 0`、`page_size > 100`，使用 `checked_sub` 与 `checked_mul` 计算 `offset` 防整数溢出（非法统一返回 `ErrorCode::BadRequest`）；
  - 保留 `PageData<T>` 原导出字段布局不变，新增便捷构造器 `PageData::new(items, total, page, page_size)`。
- **游标分页**（参考旧系统 `AdminLoginLogController`）：
  - `CursorPageQuery`（`cursor: Option<i64>` 须 `> 0`，`size` 默认 `20`、范围 `10..=50`），`fetch_limit()` 返回 `size + 1`；
  - `CursorPageData<T>::from_fetched(rows, size, cursor_of)`：纯函数自动按多取的 1 行判定 `has_more`，截断至 `size` 并提取 `next_cursor`。
- **搜索关键词归一化**（参考旧系统 `max_search_length = 100`）：
  - `normalize_search_keyword(raw: Option<&str>) -> AppResult<Option<String>>`：裁剪首尾空白（空串返回 `Ok(None)`），拒绝 `\0`，按 Unicode 字符数 `.chars().count() > 100` 拒绝超长输入。

### 4.3 Redis 分布式锁原语

- **实现位置**：[`backend/crates/rhenium-infra/src/cache/keys.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/keys.rs)、[`backend/crates/rhenium-infra/src/cache/lock.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/lock.rs)、[`backend/crates/rhenium-infra/src/cache/mod.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/mod.rs)
- **锁键安全边界**：
  - `RedisKey::is_lock_key()` 仅对 `LockContestRank(ContestId)` 与 `LockCronJob(&str)` 返回 `true`；
  - `validate_lock_key()` 拒绝所有非锁键，并拒绝空串/纯空白/含空白或控制字符的 `LockCronJob` 名称。
- **锁获取、归属保护与生命周期**：
  - `LockLease { key, token }`：每次加锁用 `Uuid::new_v4()` 生成全局唯一 owner token；不依赖同步 `Drop` 解锁，避免静默漏释。
  - `acquire_lock(key, ttl)`：校验锁键与毫秒 TTL（拒绝 `0`、亚毫秒截断与 `u64` 溢出），执行 `SET <key> <token> NX PX <ttl_ms>`，`OK` 返回 `Ok(Some(lease))`，`nil` 返回 `Ok(None)`（正常竞争）。同时提供 `acquire_lock_default_ttl(key)`（复用注册表默认 `10s`）。
  - `release_lock(&lease)`：Lua 原子脚本比对 `GET KEYS[1] == ARGV[1]` 后执行 `DEL`，绝不误删他人锁。
  - `renew_lock(&lease, ttl)`：校验 TTL 后通过 Lua 原子脚本比对归属并执行 `PEXPIRE`。
  - `try_with_lock(key, ttl, work)`：竞争未获锁直接跳过业务返回 `Ok(None)`；获锁后无论业务返回 `Ok` 或 `Err` 均执行 `release_lock`，释放失败仅打 `tracing::warn!` 且绝不覆盖业务返回值或错误。

### 4.4 文件存储目录规范与安全校验

- **实现位置**：[`backend/crates/rhenium-infra/src/config.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/config.rs)、[`backend/crates/rhenium-infra/src/storage.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/storage.rs)、[`.env.example`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/.env.example)、[`deploy/compose.dev.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.dev.yml)、[`deploy/compose.prod.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.prod.yml)
- **配置扩展**：`ApiConfig` 与 `JudgerConfig` 均新增 `data_dir: PathBuf`（`DATA_DIR`，默认 `/data/rhenium`），校验非空、无 `\0`、必须为绝对路径且不含 `..`；Compose 仅向 API 与 Judger 透传 `DATA_DIR`，`go-judge` 零改动。
- **目录规范（`StoragePaths` + `UploadCategory`）**：
  - `upload/{site,problem,contest,issue}`、`judge/testcase/problem_{pid}`、`tmp`；提供幂等 `ensure_base_dirs()`。
- **四层文件安全防线**：
  1. **文件名白名单（`validate_safe_filename`）**：严格匹配 `^[a-zA-Z0-9_][a-zA-Z0-9_-]*\.[a-zA-Z0-9]+$` 且 `<= 128` 字节，拒绝多点号、隐藏文件、`-` 开头、斜杠/反斜杠、`\0`、非 ASCII。
  2. **读取/写入路径与符号链接防护**：`resolve_existing_file_within` 与 `resolve_safe_write_path` 先规范化基目录，通过 `symlink_metadata` 拒绝符号链接与目录，再校规范路径包含在基目录内（不存在返 `ErrorCode::FileNotFound`，逃逸/符号链接返 `ErrorCode::FilePathInvalid`）。
  3. **Zip-Slip 防护**：`validate_archive_entry_path` 拒绝前导 `/`、反斜杠、盘符 `:`、`.`、`..`、空段与控制字符；`resolve_archive_extract_path` 逐级遍历路径分量检查 `symlink_metadata` 与规范前缀，拦截中间目录符号链接逃逸。
  4. **图片上传校验（`validate_image_upload`）**：限制 `1 ..= 10 MiB`（`MAX_IMAGE_BYTES`），同步校验文件名白名单、真实文件魔数（JPEG `FF D8 FF`、PNG 8 字节头、GIF87a/GIF89a、**WebP `RIFF....WEBP`**）、扩展名与声明 MIME（去除 `;` 参数后）三方完全一致。

### 4.5 异步系统错误日志记录器与 API 停机排空

- **实现位置**：[`backend/crates/rhenium-infra/src/error_log.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/error_log.rs)、[`backend/apps/rhenium-api/src/main.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-api/src/main.rs)
- **强类型记录与安全归一化**：
  - `ErrorService::{Api, Judger}`（`"api"` / `"judger"`）与 `ErrorLevel::{Warn, Error, Fatal}`（`"WARN"` / `"ERROR"` / `"FATAL"`）严格对齐 `system_error_log` 表约束；
  - `SystemErrorRecord` 在构造与入队时双保险归一化：`trace_id` / `error_code` 按 UTF-8 字符边界安全截断至 `<= 64` 字符（空串转 `None`）；空 `message` 回退 `"(empty error message)"` 并截断至 `4096` 字符；`detail` 截断至 `32_768` 字符；非 JSON Object 的 `context` 归一为 `{}`。
- **非阻塞背压与容错 Worker**：
  - `SystemErrorLogger::spawn(pool)` 创建容量 `1024`（`DEFAULT_ERROR_LOG_CAPACITY`）的有界 `mpsc` 通道；
  - `record(&self, entry) -> bool` 仅调用 `try_send`，满队或已关闭时打 `tracing::warn!` 并返回 `false`，绝不阻塞请求热路径；
  - 后台任务使用参数化 SQL 写入 `system_error_log`（`sqlx::types::Json` 绑定 `JSONB`），单次写库失败仅告警并继续处理后续记录；
  - `SystemErrorLogWorker::shutdown(timeout)` 在超时内等待队列排空，超时则记录告警并 `abort()` 句柄。
- **`rhenium-api` 装配与优雅停机顺序**：
  - `AppState` 新增 `storage: StoragePaths` 与 `error_logger: SystemErrorLogger` 及对应 `FromRef<AppState>`；
  - 停机时严格按三步执行：`axum::serve` 优雅结束并消耗释放全部 `AppState`/`SystemErrorLogger` sender -> `error_log_worker.shutdown(5s)` 趁连接池仍存活完成排空 -> `pool.close().await`。

---

## 5. 涉及文件与职责清单（提交 `d8a70de`，共 23 个文件）

| 层次 | 文件路径 | 核心职责 |
| --- | --- | --- |
| Workspace 配置 | [`backend/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/Cargo.toml)、[`backend/Cargo.lock`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/Cargo.lock) | 引入 `time 0.3`，开启 `sqlx`/`utoipa` 的 `time` 特性；为 `rhenium-infra` 增加 `uuid` 内部依赖边 |
| 核心库 `rhenium-core` | [`backend/crates/rhenium-core/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/Cargo.toml) | 接入 `time.workspace`，定义默认关闭的可选 `sqlx = ["dep:sqlx"]` 特性 |
| 核心库 `rhenium-core` | [`backend/crates/rhenium-core/src/types.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/types.rs) | `UtcDateTime` 强类型 UTC 封装；6 个领域 ID 反序列化正数修复、`TryFrom`/`From` 与 Postgres `INT8`/数组 `sqlx` 适配 |
| 核心库 `rhenium-core` | [`backend/crates/rhenium-core/src/pagination.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/pagination.rs) | `PageQuery`/`NormalizedPage`、`CursorPageQuery`/`CursorPageData<T>`、`normalize_search_keyword` 及单元测试 |
| 核心库 `rhenium-core` | [`backend/crates/rhenium-core/src/response.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/response.rs) | 为现有 `PageData<T>` 新增 `PageData::new()` 构造器（不改导出字段） |
| 核心库 `rhenium-core` | [`backend/crates/rhenium-core/src/lib.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-core/src/lib.rs) | 统一 re-export `UtcDateTime` 与分页/搜索模型，附时间 RFC3339 与 `TIMESTAMPTZ` 单元测试 |
| 基础设施 `rhenium-infra` | [`backend/crates/rhenium-infra/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/Cargo.toml)、[`backend/crates/rhenium-infra/src/lib.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/lib.rs) | 开启 `rhenium-core/sqlx`，引入 `uuid.workspace`，导出 `storage` 与 `error_log` 模块 |
| 基础设施 `rhenium-infra` | [`backend/crates/rhenium-infra/src/cache/keys.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/keys.rs)、[`backend/crates/rhenium-infra/src/cache/lock.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/lock.rs)、[`backend/crates/rhenium-infra/src/cache/mod.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/cache/mod.rs) | 锁键白名单分类、`LockLease`、`SET NX PX` 加锁、Lua 原子释放/续期与 `try_with_lock` |
| 基础设施 `rhenium-infra` | [`backend/crates/rhenium-infra/src/config.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/config.rs) | 为 `ApiConfig` 与 `JudgerConfig` 增加并校验绝对路径 `data_dir`（`DATA_DIR`） |
| 基础设施 `rhenium-infra` | [`backend/crates/rhenium-infra/src/storage.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/storage.rs) | 存储目录规范、文件名白名单、规范化路径与符号链接防护、Zip-Slip 校验、10MB 图片魔数/MIME 校验（含 `webp`） |
| 基础设施 `rhenium-infra` | [`backend/crates/rhenium-infra/src/error_log.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-infra/src/error_log.rs) | `ErrorService`/`ErrorLevel`/`SystemErrorRecord`、`SystemErrorLogger` 非阻塞队列与 `SystemErrorLogWorker` 排空停机 |
| 业务域清单 | [`rhenium-user/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-user/Cargo.toml)、[`rhenium-problem/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-problem/Cargo.toml)、[`rhenium-contest/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-contest/Cargo.toml)、[`rhenium-submission/Cargo.toml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/crates/rhenium-submission/Cargo.toml) | 显式启用 `rhenium-core` 的 `sqlx` feature 以直接绑定领域主键与 `UtcDateTime` |
| API 入口 | [`backend/apps/rhenium-api/src/main.rs`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/apps/rhenium-api/src/main.rs) | 装配 `StoragePaths` 与 `SystemErrorLogger` 到 `AppState + FromRef`，编排停机排空与连接池关闭顺序 |
| 环境与部署 | [`.env.example`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/.env.example)、[`deploy/compose.dev.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.dev.yml)、[`deploy/compose.prod.yml`](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/deploy/compose.prod.yml) | 新增 `DATA_DIR=/data/rhenium` 示例并向 API / Judger 透传（`go-judge` 零改动） |

---

## 6. 已通过验证门禁（基线 `d8a70de`）

- `make fmt-check` — 通过
- `cargo test -p rhenium-core --locked`（18 通过）/ `cargo test -p rhenium-core --features sqlx --locked`（20 通过）
- `make check` — 通过（全 workspace 79 个 Rust 单元测试全绿、`verify-contracts.sh` 6/6 零漂移、前端 `vp check` 与 `vp test` 1/1 通过）
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` — 0 告警通过
- `cargo deny --locked check --hide-inclusion-graph all` — `advisories / bans / licenses / sources` 全绿（0 豁免）
- `cargo audit --file backend/Cargo.lock` — 378 依赖 0 漏洞 0 告警
- `make openspec-check` — 6 个主规范 + 1 个已归档变更全部通过
- `docker compose -f deploy/compose.dev.yml config --quiet` 与 `deploy/compose.prod.yml config --quiet` — 均通过
