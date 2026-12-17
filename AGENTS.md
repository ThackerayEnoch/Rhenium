# Rhenium 工程规则

本文件是 Neon、执行 GPT 和审计员共享的工程入口。下表命中的规范同样具有约束力。角色说明决定分工，Skill 提供操作方法，均不得降低工程门槛。文档路径相对 `Rhenium/`。

## 开始工作

1. 修改前运行 `git status --short --branch`，保留已有暂存、未暂存和未跟踪内容。未经明确要求不提交。未经用户明确要求并确认影响，禁止 `git reset`、`git clean`、全量 checkout/restore、stash 和 `git add -A`。
2. 核对用户决定、[需求基线](docs/schema-and-requirements.md)、相关 OpenSpec、实现、迁移和生成契约。不得猜测架构、表列、接口或安全属性。按[变更流程](docs/standards/openspec-workflow.md)分类。持久业务行为、API/数据库契约及跨模块功能先建立并审阅 Change。Level 2、3 实施前须人工审阅，AI 终审不能代替。计划外需求先更新 Change。
3. 优先查现有依赖的类型、文档与能力，采用最简可靠实现。清理范围内未对外暴露的废弃路径，不留无用兼容层。禁止夹带重构、投机抽象、弱化安全或静默改变行为。公开契约与迁移仍走审阅流程。

## 架构与事实来源

- Nginx 反代前端及 `rhenium-api`。API 编排跨域业务，投递 `judge.task`，消费 `judge.result` 并按 `judge_version` 和状态 CAS 落库。无状态 `rhenium-judger` 调用 `go-judge`，不直连数据库。公网高对抗判题必须使用独立 VM 或主机。不得把局部验证当作发布批准。
- 数据库结构以[初始迁移](db/migrations/0001_init.sql)和后续有序迁移为准。禁用外键，跨表写删必须显式使用 `sqlx::Transaction`。表写入与关联缓存失效归属唯一，提交成功后失效。
- HTTP 路由、DTO 与安全要求以 `utoipa` OpenAPI 为准。`ts-rs` 仅用于有实际消费者的非 HTTP 跨边界类型。禁止手改生成物。变更 DTO、路由或错误码后显式执行 `make sync-contracts` 并审查差异。验证用 `make verify-contracts`，禁止静默回写。

## 按任务读取

动手前读取所有命中行，跨域任务合并读取。只加载当前阶段适用的 Skill。未安装或无法调用时直接查阅相应规范及项目内 `SKILL.md`，保留同等检查要求。

| 触发条件 | 必读依据与操作入口 |
| --- | --- |
| 方案、行为变更、变更归档 | [OpenSpec](docs/standards/openspec-workflow.md) 及相关 Change、主规格。按阶段选择 `openspec` 系列 |
| Rust、异步、依赖、分层、测试布局 | [Rust](docs/standards/rust.md) |
| 数据库、统计、缓存、HTTP、队列、判题回写 | [数据与 API](docs/standards/database-and-api.md)。实施跨层变更用 [API/DB Skill](.agents/skills/rhenium-api-db-change/SKILL.md) |
| 鉴权、文件、判题、部署、测试设计 | [安全与测试](docs/standards/security-and-testing.md)。判题另读[执行设计](docs/judger-domain-design.md)，相应审阅用[判题审查 Skill](.agents/skills/rhenium-security-judge-review/SKILL.md) |
| React、Vite+、TypeScript、主题及迁移 | [前端规范及技能选择表](docs/standards/frontend.md) |
| Git 操作、CI、锁文件 | [Git 治理](docs/standards/git-governance.md) |
| 验证、验收、交付 | [验证命令](docs/standards/verification-commands.md)。完整门禁用[质量检查 Skill](.agents/skills/rhenium-quality-gates/SKILL.md) |

## 交付

按任务范围运行适用验证，检查最终差异。分别报告执行的命令与结果、未覆盖项及风险。禁止把未运行、环境阻断或他人报告的检查写成自己验证通过。
