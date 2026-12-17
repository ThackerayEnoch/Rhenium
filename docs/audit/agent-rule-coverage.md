# Rhenium 工程指令覆盖核对 · 2026-12-16

本表记录迁移证据，不作为新的工程规则入口。旧行号取自 `git show ebb7ff7:AGENTS.md`。`soul.md` 以本轮开始时已有的未跟踪文件为准。核对对象包括两个 CLI 入口、ORCA 角色文件、六份原规范和项目内 16 个 Skill。未改业务逻辑、全局技能、ORCA 配置或任务状态。

## 先行审计发现

| 原问题 | 证据与处理 |
| --- | --- |
| 工作区保护重复，格式化脚本有写入模式，验证命令链接失效 | 对照 [Makefile](../../Makefile) 和 [Rust 脚本](../../scripts/rust-check.sh)。合并保护条款，补齐[验证命令](../standards/verification-commands.md)，标出写操作和完整门禁 |
| 数据与 Rust 文档使用旧消息名，旧文档声称内部任务仍在公开 schema，监控接口均无安全声明 | [内部类型](../../backend/crates/rhenium-core/src/judge.rs) 为 `InternalJudgeTask`、`InternalJudgeResult`。[当前 OpenAPI](../../contracts/openapi.json) 无旧任务 schema，监控路由已有认证声明。改为逐路由比对，不能据此认定所有运行时行为都已一致 |
| 开发端口、编译鉴权、镜像文件及隔离结论互相矛盾 | 核对 [开发 Compose](../../deploy/compose.dev.yml)、[生产 Compose](../../deploy/compose.prod.yml)、[编译处理器](../../backend/apps/rhenium-judger/src/http.rs)、[镜像定义](../../deploy/docker/)和[历史审查](go-judge-isolation-review.md)。区分默认值、实际部署、历史测试和适用范围，未新增发布批准 |
| OpenSpec Skill 示例使用裸命令，项目约定使用本地依赖 | 工作流明确 `pnpm exec openspec` 与 Make 入口，保留 CLI 生成的 7 个 Skill。跨域 Change 仍独立于实现任务拆分 |
| 前端 Skill 汇编文档的三条规则链接缺少 `rules/` | [前端规范](../standards/frontend.md)给出可用直达链接。保留锁定的 6 个第三方 Skill，原汇编文档的三处链接仍需上游修正 |

## 原 AGENTS.md 逐组对照

| 原章节与行号 | 保留的要求 | 现行位置 |
| --- | --- | --- |
| 导言、第一章 3–12 | 先读实现与契约、拓扑、需求、迁移顺序、OpenAPI 与 ts-rs 分工、禁止手改 | [共享入口](../../AGENTS.md) · 架构与事实来源 |
| 第二章 18–22 | 先审 Change、人工审阅、禁止越界和弱化安全、依赖优先、清理内部废弃路径、如实交付 | [共享入口](../../AGENTS.md) · 开始工作与交付、[分级流程](../standards/openspec-workflow.md) |
| 三.1 26–28 | 生产禁用项、测试例外、错误转换 | [Rust](../standards/rust.md) · 生产代码与异步边界 |
| 三.2 29–32 | Redis 键集中注册、ErrorCode、六类领域 ID | [Redis 与队列](../standards/database-and-api.md)、[Rust](../standards/rust.md) |
| 三.3 33–39 | 无外键、显式事务、参数化、统计原子更新、重判重算、版本与状态 CAS、N+1、写入归属和只读投影 | [数据写入与查询](../standards/database-and-api.md) |
| 三.4 40–43 | 禁止全键扫描命令、提交后批量失效、登录 TTL、赛内覆写隔离及消息下发 | [Redis 与队列](../standards/database-and-api.md) |
| 三.4 44 | 路由档位、两种权限中间件、PolicyGuard、文件读写边界 | [访问策略](../standards/security-and-testing.md) |
| 三.5 45–49 | 禁止阻塞、跨 await 持锁与禁用方法，显式超时和并发限制 | [Rust](../standards/rust.md) · 生产代码与异步边界 |
| 三.6 50–53 | Handler 与 Service 返回值、垂直拆分、trait 使用条件、业务 crate 隔离、API 编排、判题依赖 | [Rust](../standards/rust.md) · 分层和职责 |
| 三.6 54 | 权限、罚时与排序、重判、CIDR、幂等、缓存键必测 | [测试要求](../standards/security-and-testing.md) |
| 三.7 55–56 | 新增与升级审查、三文件触发、RustSec 豁免、离线快照、冗余依赖人工复核 | [依赖审查](../standards/rust.md)、[依赖门禁](../standards/verification-commands.md) |
| 第四章 60–64 | pnpm、禁用其他锁文件、统一请求、禁止 any 与重复类型、Vite+ 工具链 | [前端规范](../standards/frontend.md) |
| 第五章 68–81 | 工作目录、综合检查、独立格式门禁、两类 OpenSpec 校验、契约只读比对和按需构建 | [验证命令](../standards/verification-commands.md) |
| 第六章 83–87 | 环境隔离、服务鉴权、条件性结论、独立主机、镜像证据分别核验 | [判题与发布边界](../standards/security-and-testing.md) |
| 第七章 89–91 | Git 状态、保护在途工作、危险操作确认与禁止擅自提交 | [共享入口](../../AGENTS.md) · 开始工作、[Git 治理](../standards/git-governance.md) |

## 其余入口与职责

- [GEMINI.md](../../GEMINI.md) 保留 `@./AGENTS.md`。Neon 继续澄清、定稿、拆分、初审和协调返修。ORCA 审计员保留方案审计、整块终审、复审及只读边界。人工审批照旧。
- 项目维护的 [API/DB](../../.agents/skills/rhenium-api-db-change/SKILL.md)、[质量门禁](../../.agents/skills/rhenium-quality-gates/SKILL.md)、[判题审阅](../../.agents/skills/rhenium-security-judge-review/SKILL.md) 分别负责跨层实施、验证和审查。实施方显式生成契约，审计方只读比对，完整门禁与局部证据分开记录。
- 原规范独有的测试文件布局、配置层次、多主题迁移验收、CI 版本固定、变更同步与归档要求仍保留在各自规范。覆盖核对针对指令文本，不能证明所有实现已经符合要求。
