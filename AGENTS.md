# Rhenium AI 研发与工程规范

本文件为所有在本仓库工作的 AI 助手与自动化工具提供唯一硬性规范。动手修改任何代码前，必须先阅读对应章节的现有文件与契约。

---

## 一、仓库架构与唯一事实来源

- **技术栈与拓扑**：Nginx 反代 + `rhenium-api`（模块化业务 API）+ `rhenium-judger`（异步判题机）+ `go-judge`（判题执行后端；隔离安全性尚未验证）+ `frontend`（Vite+ / React / TypeScript / pnpm）。
- **数据库 Schema 唯一事实来源**：[db/migrations/0001_init.sql](db/migrations/0001_init.sql)（及后续按序编号迁移文件）。禁止凭记忆猜测表名或列名。
- **需求基线文档**：[docs/schema-and-requirements.md](docs/schema-and-requirements.md)。
- **API 契约共享**：OpenAPI (`utoipa`) 是 HTTP 路由、DTO 与安全要求的权威来源；`ts-rs` 仅用于有实际消费者的非 HTTP 跨边界类型。修改 DTO、路由或错误码后，显式运行 `make sync-contracts` 刷新生成物；普通验证使用 `make verify-contracts`，不得在验证中静默回写。禁止手改生成目录下的任何文件。

---

## 二、变更计划与 AI 行为边界

- 修改前检查 Git 状态并阅读相关实现、迁移、生成契约和现有规范；保留所有既有 staged、unstaged 与 untracked 改动。
- 涉及持久业务行为、API/数据库契约或跨模块功能时，先按 [OpenSpec 工作流](docs/standards/openspec-workflow.md) 建立并审阅 Change，再实施；认证授权、判题安全、数据库架构、公共契约等高影响变更必须先获人工审阅。
- 不得臆造架构、API、表/列或安全属性；不得夹带重构、弱化安全、手改生成物或静默改变业务行为。发现计划外需求时先更新 Change，不擅自扩展范围。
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
   - 判题终态写入必须带 CAS 条件守卫（`WHERE status IN (5, 6, 7)`）。
   - 列表与批量接口禁止在 `for` 循环中发起 N+1 查询。
4. **缓存与安全规范**：
   - 严禁使用 `KEYS *`（在线用户等集合必须走 `ZSET` 或 `SCAN`）。
   - 数据修改事务 `COMMIT` 成功后必须显式调用 `CacheClient::invalidate_many(...)`；更新登录态必须用 `KEEPTTL` 保持过期时间。
   - 赛内时空覆写（`contest_problem`）不得写入全局题目缓存键，必须走隔离键 `RedisKey::ContestProblemLimits` 并通过 `JudgeTaskMessage` 下发给判题机。
   - 所有受保护路由必须挂载在 `protected_routes` 下并在业务层显式校验资源归属权（`PolicyGuard`），严禁为图省事跳过权限校验；所有文件读取/写入路径必须防止 `..` 路径穿越。
5. **Tokio 异步并发红线**：
   - 严禁在 `async fn` 中调用 `std::thread::sleep` 或重阻塞 `std::fs`；
   - 严禁将 `std::sync::MutexGuard` 跨越 `.await` 持有（`await_holding_lock` 已设为 deny）；
   - 所有外部 HTTP / `go-judge` 调用必须显式设置超时与 `Semaphore` 并发限制。
6. **分层职责与测试闭环**：
   - Axum Handler 仅负责参数提取、权限校验、调用 Service 与返回 `ApiResponse<T>`；核心业务逻辑放在 Service/Domain 层以便单测。
   - 涉及权限判定、ACM 罚时/排序、重判校准、IP CIDR 校验及缓存键逻辑时，必须附带对应单元测试。
7. **依赖安全与工具链基线**：
   - 新增或升级 Crate 依赖前必须经过漏洞公告与依赖来源审查（`cargo deny check advisories bans sources`、`cargo audit`），禁止在未说明原因的情况下引入多余或高风险依赖；定期用 `cargo machete` 审计冗余依赖但禁止盲目删除。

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
make fmt-check         # 独立 Rust 格式检查；当前基线有已知格式差异
```

`make check` 已包含 `make verify-contracts`，无需重复运行；`pnpm exec openspec validate --all --strict` 与 `make openspec-validate` 等价，`pnpm exec openspec validate --archived` 与 `make openspec-archived` 等价。`pnpm exec openspec status` 仅查看 Change 进度，不是校验门禁。

仅在相关场景运行 `make build`（验证 release/前端构建产物）或 `./scripts/rust-check.sh`（后端加强检查及依赖审计）。只有主动更新生成契约时才运行 `make sync-contracts`。Rust workspace 位于 `backend/Cargo.toml`，Cargo 命令必须显式指定该 manifest 或从 `backend/` 执行。

## 六、已知安全与部署阻断项（不得误述为已解决）

- `go-judge` 当前在两个 Compose 文件中使用 `privileged: true`；开发 Compose 还发布 `5050:5050` 且未限定宿主机绑定地址。容器能启动不代表不可信代码已安全隔离。未完成专项威胁建模、最小权限评估与对抗测试前，禁止生产运行真实不可信提交。
- `rhenium-judger` 的 `/internal/compile-*` 当前是无应用鉴权的占位路由，尚未消费 `GO_JUDGE_TOKEN`；禁止将其描述为已认证的判题执行服务。
- `contracts/openapi.json` 当前未声明 submission/admin-monitor 路由的安全 scheme/requirements，尽管运行时 router 已挂载认证中间件。契约与运行行为一致性尚未完成。
- `deploy/docker/Dockerfile.{api,judger,frontend-dev,web}` 与 `deploy/compose.dev.yml` 已就位，但在无 Docker 守护进程的受限环境或未跑通 `docker compose build` 前，不得宣称镜像构建与容器运行时已验证。

## 七、工作区保护

修改前必须检查 `git status --short --branch`，保留所有 staged、unstaged 与 untracked 内容。禁止 `git reset`、`git clean`、全量 checkout/restore、stash、`git add -A`，除非用户明确要求且确认具体影响。未经用户要求不提交。
