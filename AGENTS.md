# Rhenium AI 研发与工程规范

本文件为所有在本仓库工作的 AI 助手与自动化工具提供唯一硬性规范。动手修改任何代码前，必须先阅读对应章节的现有文件与契约。

---

## 一、仓库架构与唯一事实来源

- **技术栈与拓扑**：Nginx 反代 + `rhenium-api`（模块化业务 API、跨多域编排与 `judge.result` 落库消费者）+ `rhenium-judger`（无状态判题调度节点；不直连数据库，通过 `judge.task` / `judge.result` 双队列与 API 异步交互）+ `go-judge`（判题执行后端；隔离安全性尚未验证）+ `frontend`（Vite+ / React / TypeScript / pnpm）。
- **数据库 Schema 唯一事实来源**：[db/migrations/0001_init.sql](db/migrations/0001_init.sql)（及后续按序编号迁移文件）。禁止凭记忆猜测表名或列名。
- **需求基线文档**：[docs/schema-and-requirements.md](docs/schema-and-requirements.md)。
- **API 契约共享**：OpenAPI (`utoipa`) 是 HTTP 路由、DTO 与安全要求的权威来源；`ts-rs` 仅用于有实际消费者的非 HTTP 跨边界类型。修改 DTO、路由或错误码后，显式运行 `make sync-contracts` 刷新生成物；普通验证使用 `make verify-contracts`，不得在验证中静默回写。禁止手改生成目录下的任何文件。

---

## 二、变更计划与 AI 行为边界

- 修改前检查 Git 状态并阅读相关实现、迁移、生成契约和现有规范；保留所有既有 staged、unstaged 与 untracked 改动。
- 涉及持久业务行为、API/数据库契约或跨模块功能时，先按 [OpenSpec 工作流](docs/standards/openspec-workflow.md) 建立并审阅 Change，再实施；认证授权、判题安全、数据库架构、公共契约等高影响变更必须先获人工审阅。
- 不得臆造架构、API、表/列或安全属性；不得夹带重构、弱化安全、手改生成物或静默改变业务行为。发现计划外需求时先更新 Change，不擅自扩展范围。
- 优先深挖现有依赖的能力与类型/文档再编写新实现，避免重复造轮子；选择满足当前需求的最简可靠实现，避免投机性过度抽象。对未对外暴露的内部废弃路径直接清理，不保留无用兼容垫片（涉及数据库迁移与公开契约的变更仍按 OpenSpec 流程审阅）。
- 完成后运行适用验证并如实报告命令、结果、未覆盖项和风险；不得把未运行的检查说成通过。未经明确要求不提交。

## 三、Rust 编码铁律（受 `[workspace.lints]` 与 Clippy `-D warnings` 强制校验）

1. **生产代码零崩溃路径**：
   - `crates/` 与 `apps/` 业务代码中**严禁**出现 `.unwrap()`、`.expect()`、`panic!()`、`todo!()`、`unimplemented!()`、`dbg!()` 及 `unsafe`；所有错误通过 `?` 转换为 `rhenium_core::AppError`。
   - `.unwrap()` / `.expect()` 仅允许在 `#[cfg(test)]` 单元测试中使用（由 `backend/clippy.toml` 放行）。
2. **禁止裸字符串与裸 ID**：
   - **Redis Key**：严禁在业务模块拼接 Redis Key 字符串，必须在 `rhenium-infra/src/cache/keys.rs` 的 `RedisKey` 枚举集中注册；
   - **错误码**：严禁返回数字码或裸 HTTP 状态，统一使用 `rhenium-core/src/error.rs` 中的 `ErrorCode` 枚举；
   - **领域 ID**：接口 DTO 与 Service 边界优先使用 `UserId`、`ProblemId`、`ContestId`、`SubmissionId`、`NoticeId`、`IssueId` Newtype。
3. **无外键下的数据库与事务规范**：
   - 本库禁用数据库外键；任何跨表写/删操作必须显式包裹在 `sqlx::Transaction` 事务内。
   - 严禁使用 `format!` 拼接 SQL，必须使用 `$1, $2` 参数化绑定。
   - 统计计数（`user_statistics`、`problem_statistics`）必须用单条原子 `INSERT ... ON CONFLICT DO UPDATE`，**严禁“先查再算再写”**；重判必须从 `submission` 事实表按 `COUNT(*) FILTER` 幂等重算，禁止 `-1` 反向扣减。
   - 判题终态写入由 `rhenium-api` 消费 `judge.result` 执行，必须带 `judge_version` 与 CAS 条件守卫（`WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7)`）。
   - 列表与批量接口禁止在 `for` 循环中发起 N+1 查询。
   - **写入归属唯一、读侧允许投影重叠**：核心表的 `INSERT`/`UPDATE`/`DELETE` 与关联缓存失效仅由其归属 Crate 负责，跨表联动写由编排层开启 `sqlx::Transaction` 并传入 `&mut Transaction` 组合调用；`rhenium-infra` 不存放业务表结构体。各业务 Crate 列表/榜单/详情查询可直接编写只读 `JOIN` 与按需字段的轻量 `FromRow`/DTO 投影，不维护全表实体。
4. **缓存与安全规范**：
   - 严禁使用 `KEYS *`（在线用户等集合必须走 `ZSET` 或 `SCAN`）。
   - 数据修改事务 `COMMIT` 成功后必须显式调用 `CacheClient::invalidate_many(...)`；更新登录态必须用 `KEEPTTL` 保持过期时间。
   - 赛内时空覆写（`contest_problem`）不得写入全局题目缓存键，必须走隔离键 `RedisKey::ContestProblemLimits` 并通过 `JudgeTaskMessage` 下发给判题机。
   - 所有受保护路由必须按访问级别挂载到 `rhenium-api` 的对应路由档位（`optional_auth` / `authenticated` / `admin_monitor`，一般管理路由在 `authenticated` 档下叠加路由级 `require_permission_middleware` 或 `require_permission_prefix_middleware`），并在业务层按需用 `PolicyGuard` 显式校验资源归属权与角色层级，严禁为图省事跳过权限校验；所有文件读取/写入路径必须防止 `..` 路径穿越。
5. **Tokio 异步并发红线**：
   - 严禁在 `async fn` 中调用 `std::thread::sleep` 或重阻塞 `std::fs`；
   - 严禁将 `std::sync::MutexGuard` 跨越 `.await` 持有（`await_holding_lock` 已设为 deny）；
   - `std::thread::sleep`、`std::env::{set_var,remove_var}`、`std::process::exit`、`std::mem::{transmute,forget}` 已由 `backend/clippy.toml` 的 `disallowed-methods` 与 `disallowed_methods = "deny"` 强制拦截；
   - 所有外部 HTTP / `go-judge` 调用必须显式设置超时与 `Semaphore` 并发限制。
6. **模块组织、分层职责与测试闭环**：
   - Axum Handler 仅负责 Extractor 参数提取、权限校验、调用业务函数并包装返回 `AppResult<ApiResponse<T>>`；内部 Service 与数据访问函数统一返回 `AppResult<T>`，不提前包裹 `ApiResponse`。
   - 业务 Crate 内部按子业务能力垂直拆目录演进，避免单文件膨胀；优先使用 `pub async fn` 与显式参数传参，无多实现或测试替身需求时不引入单实现 `trait`。
   - 业务 Crate 之间禁止相互依赖；跨多域用例编排与 `judge.result` 消费落库统一收口于 `apps/rhenium-api` 应用编排模块，不堆入 `main.rs` 或 `rhenium-core`。`rhenium-judger` 仅依赖 `rhenium-core` 与 `rhenium-infra`（无数据库依赖，也不依赖 `rhenium-submission`）。
   - 涉及权限判定、ACM 罚时/排序、重判校准、IP CIDR 校验、结果回写幂等及缓存键逻辑时，必须附带对应单元测试。
7. **依赖安全与工具链基线**：
   - 新增或升级 Crate 依赖前必须经过漏洞公告、许可证与依赖来源审查（`cargo deny check all`、`cargo audit`），禁止在未说明原因的情况下引入多余或高风险依赖；若确需临时豁免某个 RustSec 公告，必须在 `backend/deny.toml` 写明可达性/影响面、上游约束及复审截止日期。改动涉及 `backend/Cargo.toml`、`backend/Cargo.lock` 或 `backend/deny.toml` 时必须执行 `cargo deny` 与 `cargo audit`；在无外网或共享 advisory-db 锁只读的受限环境中，允许把本地缓存的 advisory-db 复制到 `/tmp` 后执行离线/`--no-fetch` 检查，并如实注明所用快照 revision。定期用 `cargo machete` 审计冗余依赖但禁止盲目删除。

---

## 四、前端（Vite+ / React / TS）规范

- 包管理器固定使用 **`pnpm`**（不得混入 `bun.lock` 或 `package-lock.json`）。
- 请求统一通过 `frontend/src/api/` 基于 `openapi-fetch` 调用 `generated/schema.d.ts` 生成类型，禁止手写重复请求类型或使用 `any`。
- 格式化、Lint（Oxlint/Oxfmt）与 Vitest 全部通过 `vite.config.ts` 中的 `vp` 命令执行，禁止额外引入 `.eslintrc` / `.prettierrc`。

---

## 五、改动验证命令

各命令的作用、覆盖范围、等价入口与使用场景见 [验证命令参考](docs/standards/verification-commands.md)。在 `Rhenium/` 根目录按改动范围执行，并如实报告失败和未运行项：

```bash
make check             # 日常综合门禁：Clippy、Rust tests、契约比对、前端 check/test
make openspec-validate # 活动 OpenSpec Changes/Specs 严格校验
make openspec-archived # 已归档 Changes 校验
make fmt-check         # 独立 Rust 格式检查；必过绿灯门禁
```

`make check` 已包含 `make verify-contracts`，无需重复运行；`pnpm exec openspec validate --all --strict` 与 `make openspec-validate` 等价，`pnpm exec openspec validate --archived` 与 `make openspec-archived` 等价。`pnpm exec openspec status` 仅查看 Change 进度，不是校验门禁。

仅在相关场景运行 `make build`（验证 release/前端构建产物）或 `./scripts/rust-check.sh`（后端加强检查及依赖审计）。只有主动更新生成契约时才运行 `make sync-contracts`。Rust workspace 位于 `backend/Cargo.toml`，Cargo 命令必须显式指定该 manifest 或从 `backend/` 执行。

## 六、已知安全与部署阻断项（不得误述为已解决）

- 开发 Compose 的 `go-judge` 仅绑定宿主机 `127.0.0.1:5050`；生产 Compose 的 `go-judge` 仅加入 `internal_judge_net`，不发布宿主机端口。按 ADR-0002 保留 `privileged: true`，并配置 `ES_NO_FALLBACK=true`、`ES_AUTH_TOKEN` Bearer 认证与 `ES_FILE_TIMEOUT=1h`。`Dockerfile.go-judge` 主机镜像构建和六项对抗隔离测试均已通过，详见 `docs/audit/go-judge-isolation-review.md`；Conditional GO 仅适用于自托管、教学和受控竞赛，公网高对抗提交必须使用独立判题 VM/主机。
- `rhenium-judger` 的 `/internal/compile-*` 使用常量时间 `X-Internal-Token` 比较并在未配置令牌时 fail closed；`HttpGoJudgeClient` 使用 `GO_JUDGE_TOKEN` Bearer 调用 go-judge。API 编译代理路由受 `problem:update` 权限保护。
- `Dockerfile.go-judge` 的主机构建与隔离测试已通过，不能据此推断完整应用镜像已验证；`Dockerfile.{api,judger,frontend-dev,web}` 的构建仍未验证，等待主机测试后再报告结果。

## 七、工作区保护

修改前必须检查 `git status --short --branch`，保留所有 staged、unstaged 与 untracked 内容。禁止 `git reset`、`git clean`、全量 checkout/restore、stash、`git add -A`，除非用户明确要求且确认具体影响。未经用户要求不提交。
