# Rhenium — Modern Online Judge Monorepo

**Rhenium** 是基于 Distributed-OnlineJudge 重构的新一代在线判题系统，采用 **Polyglot Monorepo** 与 **OpenSpec 规格驱动开发**：

- **后端 (`backend/`)**：Rust 2021 Workspace（`axum 0.8` + `tokio` + `sqlx`/PostgreSQL 16 + `redis`/`moka` + `lapin`/RabbitMQ + `utoipa 5.3` + `ts-rs`），工作区启用 `unsafe_code = "forbid"` 并禁止生产代码使用 `unwrap`/`expect`/`panic`。
- **判题与沙箱**：无状态异步 `rhenium-judger` + `go-judge` 1:1 隔离沙箱（`rhenium-judger` 不直连 PostgreSQL 或业务 Redis；测试点文件仅落盘，不入 Redis 缓存）。
- **前端 (`frontend/`)**：单目录 **Vite+ (`vp`) + React 19 + TypeScript + `openapi-fetch` + TanStack Query**（`pnpm` 管理）。
- **单一契约源 (`contracts/` + `openspec/`)**：Rust `utoipa` 自动生成 OpenAPI 3.1（`contracts/openapi.json`）与前端强类型声明（`frontend/src/api/generated/schema.d.ts`），零手工同步。

---

## 当前开发进度

> 契约与规格基线：**89 paths / 110 operations / 230 schemas**，**28** 份主 OpenSpec 规格，**11** 个已归档变更（步骤 8.5 归档后为 12）。

| 模块 | 状态 | 核心能力 |
| --- | --- | --- |
| `rhenium-core` / `rhenium-infra` / `rhenium-auth` | 已完成 | 统一 `ApiResponse` 信封与语义错误码、强类型 ID、HTTP 治理与 `trace_id`、编号迁移账本、Redis 缓存与 `moka` Singleflight、RabbitMQ 拓扑/DLQ、纯 `HttpOnly` Cookie 会话、38 项 RBAC 权限码、按服务隔离的 TOML + 环境变量配置 |
| `rhenium-user` | 已完成 | 登录/注册/首次改密、个人资料与全站过题榜、后台用户管理与批量导入、RBAC 角色/权限管理、在线会话踢出/登录日志/IP 登录策略、站点公告、反馈工单、动态系统配置、头像/站点/工单图片上传 |
| `rhenium-problem` | 已完成 | 公开与管理题库（永久禁删、防泄题活跃竞赛锁）、标签与只读语言配置、测试点 CRUD/预览/流式下载/ZIP 批量导入导出、题目图片上传 |
| `rhenium-contest` | 已完成 | 竞赛大厅与 `public`/`protected`/`private` 准入（永久禁删）、三级管理角色（创建者/协作者/只读）、赛内题单与 `COALESCE` 限额覆写、语言交集校验、赛内公告、一对一答疑与双端未读、15s 缓存 ACM/ICPC 实时排行榜、竞赛图片上传 |
| `rhenium-submission` + `judge.result` 消费者 | 已完成 | 练习/竞赛代码提交与 Redis 原子 Lua 防刷限流、游标分页提交列表、`code_share`/`open_case_result` 精细可见性与轻量进度轮询、4 范围审计重判与无 `-1` 倒扣幂等统计重算、`rhenium-api` 后台 `judge.result` CAS 消费者与优雅停机 |
| `rhenium-judger` | 核心能力已交付 | 7 语言配置、Default/SPJ/Interactive 判题、Bearer go-judge 客户端、常量时间内部编译鉴权、API 管理编译代理；[Dockerfile.go-judge 主机镜像构建与六项对抗隔离测试通过](docs/audit/go-judge-isolation-review.md)，自托管/教学/受控竞赛 Conditional GO；公网高对抗提交须使用独立判题 VM/主机；`Dockerfile.{api,judger,frontend-dev,web}` 构建未验证 |
| `rhenium-monitor` | 已完成 | 系统与 Judger 节点监控、总览、卡死提交看门狗、系统异常与操作审计日志查询/处置 |
| `frontend/` | 待开发 | Vite+ / React 19 / `openapi-fetch` / 生成式 `schema.d.ts` 与测试基建已就绪；待落地前台与管理后台业务页面 |

---

## 核心架构与业务红线

- **永久禁删**：系统不提供删除用户、题目或竞赛的功能；用户仅支持禁用/过期，题目仅支持隐藏（`visibility = 2`），竞赛仅支持下架（`is_visible = false`）。
- **纯 `HttpOnly` Cookie 认证**：登录会话令牌仅通过 `HttpOnly` Cookie 下发（JSON 响应体不返回明文 Token），修改角色/权限即时失效在线会话。
- **统计强一致**：判题终态通过 `submission.judge_version` + CAS 单事务抢占；重判禁止 `-1` 反向扣减，一律在事务内基于 `submission` 事实表用 `COUNT(*) FILTER` 幂等重算。
- **服务边界隔离**：业务领域 crate 之间零横向依赖；`config/api.example.toml` 与 `config/judger.example.toml` 严禁写入密钥且互相拒绝越界配置段（优先级 `环境变量 > TOML > 代码默认值`）。

---

## 目录结构

```text
Rhenium/
├── Makefile / justfile          # 根目录构建、契约同步、OpenSpec 与全栈质量门禁入口
├── .env.example                 # 环境变量与密钥注入模板
├── GLOSSARY.md                  # 全平台统一领域术语表
├── config/
│   ├── api.example.toml         # rhenium-api 非敏感部署与业务可调参数模板
│   ├── judger.example.toml      # rhenium-judger 独立部署配置模板
│   └── languages.toml           # 7 种判题语言与编译配置
├── contracts/                   # Rust 自动生成的 OpenAPI 3.1 与 ts-rs 共享契约
├── openspec/                    # OpenSpec 规格与归档变更（specs/ 与 changes/archive/）
├── backend/                     # Rust Cargo Workspace
│   ├── Cargo.toml
│   ├── crates/                  # core / infra / auth / user / problem / contest / submission / monitor
│   └── apps/                    # rhenium-api (业务 API + 回调消费) & rhenium-judger (判题器)
├── frontend/                    # Vite+ + React 19 + TypeScript 单目录前端
├── db/
│   ├── migrations/              # 编号化 PostgreSQL DDL（0001_init.sql 至 0004_problem_judge_case_mode.sql）
│   ├── seed/                    # 幂等角色/权限/语言/系统配置种子 SQL
│   └── legacy-migration/        # 旧版数据迁移工具目录
├── deploy/
│   ├── nginx/                   # dev.conf / prod.conf 反向代理配置
│   ├── compose.infra.yml        # 本地底座（PostgreSQL + Redis + RabbitMQ + go-judge）
│   ├── compose.dev.yml          # 全栈开发环境编排
│   └── compose.prod.yml         # 生产全栈编排
├── docs/                        # 架构基线、需求规范与各领域设计文档
└── scripts/
    ├── bootstrap-dev.sh         # 本地环境与前端依赖初始化
    ├── infra-up.sh / .ps1       # 基础设施启动与按序幂等迁移
    ├── rhenium.sh / .ps1        # 开发检查、建库与运维工具箱
    ├── sync-contracts.sh        # 同步 Rust OpenAPI/TS -> frontend/src/api/generated/
    └── verify-contracts.sh      # 只读契约一致性校验（不改写工作区）
```

---

## 快速开始

```bash
# 1. 初始化环境与前端依赖
./scripts/bootstrap-dev.sh

# 2. 启动 PostgreSQL + Redis + RabbitMQ + go-judge 并执行幂等迁移
make dev-infra        # 或 just dev-infra

# 3. 按需通过环境变量指定非敏感配置文件（密钥仍由 .env / 环境变量注入）
export RHENIUM_CONFIG=config/api.example.toml

# 4. 启动后端 API、判题器与前端开发服务
make dev-api
make dev-judger
make dev-web
```

---

## 常用开发与质量门禁命令

```bash
make fmt-check        # 检查 Rust workspace 格式化（edition 2021）
make check            # Clippy (-D warnings) + Rust 测试 + 只读契约校验 + 前端 check/test
make sync-contracts   # 重新导出 contracts/openapi.json、contracts/ts/ 与 schema.d.ts
make verify-contracts # 仅校验契约是否漂移，不修改工作区
make openspec-check   # 严格校验全部主 OpenSpec 规格与已归档变更
make build            # Rust release 构建 + 契约校验 + 前端生产构建
```

---

## 文档索引

- 领域术语与需求基线：[GLOSSARY.md](GLOSSARY.md) · [数据库结构与需求规范](docs/schema-and-requirements.md) · [仓库架构现状与已知债](docs/architecture.md)
- 基础设施与底座设计：[公共底座](docs/common-base-design.md) · [核心基础设施](docs/core-infrastructure-design.md) · [HTTP 治理与路由接缝](docs/http-governance-and-seams-design.md) · [认证、RBAC 与配置](docs/auth-rbac-and-config-design.md)
- 业务领域设计文档：[用户域核心](docs/user-domain-design.md) · [公告/工单/配置/上传](docs/user-domain-group-b-design.md) · [题目与测试点域](docs/problem-domain-design.md) · [竞赛与 ACM 排行榜域](docs/contest-domain-design.md) · [监控域](docs/monitor-domain-design.md) · [判题器域](docs/judger-domain-design.md)
- 架构决策记录：[无挂载判题器拓扑 ADR-0001](docs/adr/0001-stateless-judger-zero-mount-go-judge.md) · [go-judge 特权防御与工具链镜像 ADR-0002](docs/adr/0002-go-judge-privileged-defense-in-depth-and-toolchain-image.md)
- 判题隔离与部署安全审计：[go-judge 主机隔离评审](docs/audit/go-judge-isolation-review.md)
