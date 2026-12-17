# 数据库、缓存与 API 契约

## 数据写入与查询

- 以 [db/migrations](../../db/migrations/) 中的有序 SQL 为准。禁用外键，应用维护引用完整性，必须用数据库集成测试验证。改变此决策须先更新架构依据和迁移方案，评估锁与回滚。
- 每张核心表的 `INSERT`、`UPDATE`、`DELETE` 和关联缓存失效只由归属 crate 负责。跨表写删由编排层开启 `sqlx::Transaction`，向各归属模块传 `&mut sqlx::Transaction`。不得在 `rhenium-infra` 镜像业务表实体。
- 读取方可按需只读 `JOIN`，用轻量 `FromRow` 或 DTO 投影，不维护全表实体。敏感列仅用私有投影，排除敏感字段后方可派生公开序列化和 schema。列表、批量接口禁止循环 N+1 查询。禁止 `format!` 拼接 SQL，必须用 `$1, $2` 等绑定参数。
- `user_statistics`、`problem_statistics` 计数用单条原子 `INSERT ... ON CONFLICT DO UPDATE`，禁止先查再算再写。重判从 `submission` 事实表用 `COUNT(*) FILTER` 幂等重算，禁止 `-1` 反向扣减。
- `rhenium-api` 消费 `judge.result` 写入终态，必须同时校验版本与中间状态，使用 `WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7)`。对事务、重复回调和过期版本做数据库集成测试。

## Redis 与队列

- 键在 [RedisKey](../../backend/crates/rhenium-infra/src/cache/keys.rs) 集中注册，禁止业务模块自行拼接。禁止 `KEYS *`，在线用户等集合使用 `ZSET` 或 `SCAN`。
- 数据事务 `COMMIT` 成功后显式调用 `CacheClient::invalidate_many(...)`。更新登录态用 `KEEPTTL` 保留有效期。
- `contest_problem` 赛内时空覆写必须用 `RedisKey::ContestProblemLimits` 隔离，不写全局题目键。将有效限制随 `InternalJudgeTask` 下发。任务与结果类型见 [rhenium-core 判题契约](../../backend/crates/rhenium-core/src/judge.rs)。

## HTTP 与生成物

- Rust `utoipa` 注解生成的 OpenAPI 定义 HTTP 操作、请求、响应和安全要求。前端据此生成类型。`ts-rs` 只承载已有消费者的非 HTTP 契约，禁止重复生成 HTTP DTO。无获审需求不得公开内部 `InternalJudgeTask`、`InternalJudgeResult`。
- 对照[访问策略](security-and-testing.md)逐路由核对实际挂载、中间件与 OpenAPI 安全声明，尤其区分提交接口的可选登录、强制登录与管理监控权限。差异修正后验证生成物再宣称一致。
- DTO、路由、错误码变化时执行[契约生成与只读比对](verification-commands.md)，不得手改生成物。
