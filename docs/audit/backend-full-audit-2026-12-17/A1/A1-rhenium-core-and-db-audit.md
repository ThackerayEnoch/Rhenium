# Unit A1 独立审计：`rhenium-core` 与数据库迁移/种子基线

## 结论先行

**`FINAL_APPROVED` · Unit A1 · 第 1 轮。** 在本次限定范围内没有发现 P0/P1；确认两项 P2，其中一项在 core 类型边界，一项归属迁移引导测试（跨界 Unit A2）。因此本结论只批准 A1 的基线审计阶段，不代表这两项 P2 已修复，也不是数据库、API 或生产发布批准。

已确认错误响应将内部详情留在服务端诊断扩展中而不返回客户端；分页默认值、边界及溢出校验合理；JudgeStatus、双版本消息字段、迁移列和种子集合与已查契约一致。所有四份 SQL 迁移及初始化种子在隔离 PostgreSQL 中实际执行通过，种子重复执行成功。

## 审计头与版本

- 方案 / 单元：`backend-full-audit` / Unit A1（`rhenium-core` + `db/migrations` + `db/seed`）。
- 仓库：`/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`。
- 基线和审计对象：`master @ d408302feb429ae2f17a086308963c83c4556fef`。
- 工作区：`## master...origin/master`，干净。
- A1 指定范围摘要：`e51dbf933644a24114196d9a485583838bac12a794d491b3dd313e77834e88c6`；审计后重新计算一致。
- 原交接列出的 13 个核心/SQL/种子文件未修改。关联只读核查了 API 请求上下文中间件、提交任务调用点、权限常量、配置与 OpenSpec。
- 依据：`AGENTS.md`；Rust、database-and-api、security-and-testing、verification-commands 规范；`api-semantics`、`database-migrations`、`judge-messaging`、`rbac-authorization`、`problem-catalog`、`problem-tags-and-languages` 规格；需求基线及相关实现。

## 问题清单与参考修改方案

### A1-独审-01 · P2 · 公开 Newtype 字段允许构造负 ID，绕过正数校验

- **依据与位置**｜`backend/crates/rhenium-core/src/types.rs:100–139`，尤其第 106 行 `pub struct $name(pub NonZeroI64)`；第 124–126 行的 `new()` 明确只接受正值。类型文档同文件 210–230 行将这些 ID 定义为正整数。
- **触发路径与影响**｜任意依赖 crate 可以用 `UserId(NonZeroI64::new(-1).unwrap())` 等 tuple 构造函数绕过 `new`、`TryFrom` 和自定义反序列化的正数约束。该负值会被 `Serialize` 原样写出，并可通过 SQLx `Encode` 写入数据库；因此“类型本身始终代表正 ID”的约束不是封闭不变量。现有直接构造点包括 `rhenium-infra` 测试和 `rhenium-contest` 测试，生产调用点主要走校验构造器。本轮未复现负 ID 已进入生产请求/数据库，故定 P2，不据此推断已有数据损坏。
- **修正目标**｜外部 crate 只能经校验构造正数 ID；序列化与 SQLx 编码无法输出负值。
- **参考改进方案**｜将宏生成的 tuple 字段改为私有 `pub struct $name(NonZeroI64)`，保留 `new()`、`TryFrom<i64>` 和 `get()` 作为唯一安全入口；本 crate 内将 `.0.get()` 改为 `get()`。把跨 crate 测试中的有效 ID 改为 `new(...).expect(...)`；原先为了制造负值而直接构造 wrapper 的缓存/锁测试改为测试负值解析被拒，或将纯整数判定抽成接收 `i64` 的私有函数进行单元测试。不要新增公开 unchecked constructor。
- **最小复验**｜核心 ID 的 JSON 解析和 SQLx decode 对 `0`、负数失败；正数 JSON/SQLx round-trip 仍通过；工作区 `rg` 不再发现生产/测试代码从其他 crate 直接 tuple 构造 ID；全工作区 `cargo test` 与 Clippy 通过。
- **关闭条件**｜负 ID 不能通过任何公开 API 构造；正常正 ID 的 JSON、SQLx `BIGINT`、缓存键/锁路径保持兼容。

### A1-独审-02 · P2 · 迁移冒烟测试仍假设只有 0001/0002

- **归属**｜跨界 Unit A2（迁移引导脚本/测试）；在 A1 暴露，非核心类型或迁移 SQL 本身的错误。
- **依据与位置**｜`scripts/tests/migration-bootstrap.sh:34–36,48–50,62–70`；当前迁移目录已包含 `0001`、`0002`、`0003`、`0004`。
- **证据**｜静态核对可确认测试调用 `db_migrate_run` 时会发现全部四份文件，却在第 35 行要求账本为 `1,2`、第 49 行要求总数 `2`。此外，第 63–64 行复制当前全部迁移后再创建 `0003_failure.sql`，与现有 `0003_submission_intermediate_idx.sql` 产生重复版本，迁移器会在执行故障 SQL 之前拒绝重复编号。**我未执行此 Docker 脚本**：当前环境禁止访问 Docker socket。隔离本地 PostgreSQL 的实测（下文）确认四份迁移成功后账本应含 1–4。影响是迁移冒烟脚本过期/回滚分支失去原定覆盖；不代表生产 SQL 失败。
- **参考改进方案**｜把首次/重复运行的 ledger 断言改为精确版本 `1,2,3,4` / 数量 `4`，并补验 0003 部分索引及 0004 默认和 CHECK。回滚探针改用尚未占用的 `0005_failure.sql`，断言 0005 不入账、探针表回滚，同时确认 0001–0004 已应用状态不变。保留从旧基线迁移时提交数据和 judge_version=1 的断言。
- **最小复验**｜在一次性 PostgreSQL 执行 `scripts/tests/migration-bootstrap.sh`，确认新库 1–4 顺序、升级旧库、重复运行、未知数据库拒绝、0005 原子回滚均通过。
- **关闭条件**｜冒烟脚本在当前四迁移集合上通过，并且真正触发 SQL 错误后证明迁移 SQL 与 ledger 在同一事务回滚。

## 已核验项目

### 错误响应、封装与追踪

- `error.rs:175–227`：业务错误依据 `ErrorCode::default_http_status()` 映射状态；内部错误固定返回通用中文消息、`INTERNAL_ERROR` 和无 data 响应，原始详情只进入 `InternalErrorDiagnostic` 响应扩展。
- `http.rs:267–303`：API 中间件取出该扩展后将详情写入系统错误日志；未将其写回响应体。`error.rs:263–277,323–369` 有脱敏及扩展行为测试。
- `ApiResponse<T>::IntoResponse` 成功包络用 HTTP 200；业务错误单独经 `AppError` 返回正确 HTTP 状态，符合 `api-semantics`。
- 所有 ErrorCode 通过 exhaustive status match；代码是唯一 enum variants，序列化为 SCREAMING_SNAKE_CASE。抽样映射和 OpenAPI/TS 生成测试在核心测试通过。未发现 5xx 原始 SQL、密钥或堆栈进入客户端 body 的路径。
- `request_context.rs:15–30`：请求 ID 限 ASCII 安全字符、64 字节、拒绝空值/超限/换行/NUL；无效值重新生成 UUIDv7。`http.rs:151–199` 将同一 ID 放入 RequestContext 与 task-local，错误日志与响应共用。嵌套 task-local、并发隔离和子任务不继承测试通过。
- 生产 HTTP 中间件在 `http.rs:135–183` 生成并注入 RequestContext；直接调用 extractor 时扩展缺失则使用当前 task-local 或生成新 ID。这是有意的库回退路径，不是公网 header 信任路径。

### 分页与搜索

- `pagination.rs:7–64`：默认 page=1/page_size=20，页大小 1–100；page 0、size 0/101 和乘法溢出拒绝，offset 乘法先 checked 运算。
- `pagination.rs:68–104`：cursor 必须为正，size 固定 10–50，查询 `size+1` 不溢出。
- `CursorPageData::from_fetched` 按多取一条决定 has_more，仅有多余行时截断并取最后保留行游标。调用点先验证 CursorPageQuery。未发现当前生产路径把零 size 传给它。
- 搜索关键词先 trim，空白转 None，NUL 拒绝，按 Unicode scalar count 限 100；测试覆盖中文字符及边界。

### Judge 状态及消息边界

- `judge.rs:12–94`：全部已知判决值唯一且严格反序列化，OpenAPI integer enum 同步；仅 5/6/7 为中间态，进度排序 1/2/3/4。
- `JudgeCaseMode` 以 `fail_fast` 默认并拒绝未知模式；任务字段对旧 JSON 缺字段使用 `#[serde(default)]`，结果 `cases` 对旧 JSON 缺字段兼容空列表。`problem_judge_version` 与 `submission_judge_version` 分立，符合 judge-messaging。
- 内部任务/结果没有 `ToSchema`、`TS` 或 `#[ts(export)]` 导出。`contracts/openapi.json`、`contracts/ts/` 未发现 `InternalJudgeTask`、`InternalJudgeResult` 或遗留 `JudgeTaskMessage`，无内部消息契约外泄证据。
- 已知局限：消息反序列化只保证结构和基本枚举合法；业务不变量（版本非负、ID 存在、状态与结果字段关系）由消费者服务层继续校验，A1 没有把这类校验错误误记为 core 序列化缺陷。

### SQL schema、迁移、种子

- `0001_init.sql` 表结构与需求基线已按主要实体检查；所有关联保持无外键，与仓库禁外键约束一致。纯链接表有复合主键/唯一键；常用反向查找索引存在。
- `0002` 为旧提交添加 `BIGINT NOT NULL DEFAULT 1`；`0003` 建 `status IN (5,6,7)` 的 `updated_at` 部分索引；`0004` 为问题加 `judge_case_mode` 的 `fail_fast` 默认及两值 CHECK。
- 初始化种子含 6 个角色、38 项 permission、7 种语言及权限绑定。临时 Python 对比 `rhenium-auth/src/rbac.rs` 与 SQL seed 得到 38/38 一致、无缺失/额外权限；SQL seed 与 `config/languages.toml` 语言名集合 7/7 一致。
- 无外键核验为隔离 PostgreSQL 实测：最终外键数 0。测试数据库中 `judge_version` default=1，0003 索引定义匹配规格。

## 验证记录

### 亲自执行

1. 仓库固定性：`git status --short --branch` 为 `## master...origin/master`，HEAD `d408302feb429ae2f17a086308963c83c4556fef`；A1 快照摘要前后均为 `e51dbf933644a24114196d9a485583838bac12a794d491b3dd313e77834e88c6`。
2. Rust：在 `/tmp` 隔离副本以 Rust `1.100.1` 运行 `CARGO_NET_OFFLINE=true cargo test --manifest-path Cargo.toml -p rhenium-core --all-features --locked`：27 passed、0 failed、0 ignored（另 0 doc tests）。`cargo clippy --manifest-path Cargo.toml -p rhenium-core --all-targets --all-features --locked -- -D warnings` 退出 0。
3. SQL/种子：以 PostgreSQL 18.3 在 `/tmp` 初始化临时集群，顺序实际应用 `0001_init.sql` 至 `0004_problem_judge_case_mode.sql`，均通过；`001_init_rbac_languages.sql` 连续执行两次，均通过。查询确认 38 permissions、7 languages、judge_version 默认值、0003 索引谓词正确、外键数为 0。已停止临时 PostgreSQL。
4. 范围：审计后 `git status` 仍干净；目标 A1 文件未被改动。

### 未运行 / 边界

- `scripts/tests/migration-bootstrap.sh` 未能运行：该脚本启动 Docker 容器，环境不允许访问 Docker socket。A1-独审-02 的断言不匹配来自静态检查，四迁移实际应用由独立临时 PostgreSQL验证。
- 未执行数据库全量状态迁移器的旧数据库 adoption、幂等账本及失败事务测试；这些属于 A2 引导器验收，应在 Docker/主机环境复验。
- 未执行全仓 `make check`；本单元已运行 core all-features tests/clippy。没有运行任何写回/生成契约命令。

## 验收结论与后续

- 阻塞项：0。
- P2：A1-独审-01（core ID 表示不变量）；A1-独审-02（Unit A2 迁移冒烟脚本陈旧断言，交 A2 复查）。
- 最小整改顺序：A2 修复 bootstrap test 断言及 0005 rollback probe；A1 可在后续 core 类型维护中私有化 ID tuple 字段，并更新下游测试构造点。
- 本轮已满足 Owner 批准的 A1 独立审计交付条件；不等待这两项局部 P2 阻塞后续 A2，但在全量审计总台账保留。
- 未改代码、迁移、种子、OpenSpec 或生成物；未提交。
