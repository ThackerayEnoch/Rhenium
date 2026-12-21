# Rhenium — 现代高性能在线判题系统

**Rhenium** 是基于 Distributed-OnlineJudge 全面重构的新一代在线判题（OJ）系统，采用 **Polyglot Monorepo** 架构与 **OpenSpec 规格驱动开发**，兼顾教学练习、课程实验与高并发 ACM/ICPC 竞赛场景。

- **后端 (`backend/`)**：Rust 2021 Workspace（`axum 0.8` + `tokio` + `sqlx`/PostgreSQL 16 + `redis` + `lapin`/RabbitMQ + `utoipa 5.3` + `ts-rs`），全工作区启用 `unsafe_code = "forbid"`，生产代码禁用 `unwrap`/`expect`/`panic`。
- **判题与沙箱**：无状态异步 `rhenium-judger` 与 `go-judge` 1:1 隔离部署，支持 `default` / `SPJ` / `interactive` 判题与独立试编译代理。
- **前端 (`frontend/`)**：**Vue 3 + TypeScript + PrimeVue + Tailwind CSS + Vite+ (`vp`) + `openapi-fetch`**，完整提供 Classic 风格前台（题库、评测、竞赛、反馈、个人主页）与管理后台（仪表盘、题库、比赛、用户、安全与系统设置）。
- **单一契约源 (`contracts/` + `openspec/`)**：由 Rust `utoipa` 与 `ts-rs` 自动生成 OpenAPI 3.1（`contracts/openapi.json`）及前端强类型声明（`frontend/src/api/generated/schema.d.ts`），消除前后端接口漂移。

---

## 核心优化与特点

### 1. 多实例高并发分布式缓存与防击穿引擎
- **全量分布式锁 + 进程内 Singleflight**：17 族共享业务与静态缓存统一接入 `v2` 命名空间，结合进程内无驻留 Singleflight 与 Redis 原子 Lua 租约发布脚本，200+ 并发回源合并为单次数据库快照查询（`REPEATABLE READ READ ONLY`），租约过期自动放弃写入，避免缓存雪崩与脏写。
- **PostgreSQL 权威代际（`cache_epoch`）与防崩溃撤权**：敏感缓存通过 PostgreSQL 事务内原子递增版本号失效，无“Redis 缺键回退旧版本”隐患；RBAC/角色变更与 `session_revocation_outbox` 同事务落库，确保进程异常退出后旧会话仍立即失效。
- **开赛 5 秒合并排行榜窗口**：ACM/ICPC 排行榜采用严格 **5 秒合并窗口 + 统一绝对截止时间**，普通判题完成不打断窗口（高并发刷榜每 5 秒最多重算一次），管理员重判与榜单结构变更仍事务内即时失效；前端基于服务端时间差显示刷新倒计时，抗客户端时钟偏差。

### 2. 高频接口 15 分钟权限缓存与安全红线
- **接口级鉴权决策缓存**：跨 RBAC、题目、竞赛、答疑、工单与提交的权限判定结果统一缓存至多 900 秒，并在发布与命中两阶段校验 `valid_until` 时间边界（如开赛/结赛/过期时刻），敏感写操作仍强制事务内二次校验。
- **纯 `HttpOnly` Cookie + 全站登录墙 + IP 登录策略**：登录会话仅通过 `HttpOnly` Cookie 下发（响应体绝不暴露明文 Token）；支持按用户配置 IPv4/IPv6 CIDR 白名单、公私网范围与实时过期校验，并提供在线会话即时踢出与游标分页登录审计日志。
- **动态全局功能开关与永久禁删**：支持后台实时控制注册、强制学号、头像上传、修改资料、代码提交、问题反馈等全局开关（后端 fail-closed 拦截）；系统永久不提供删除用户、题目或竞赛的接口，仅支持禁用、过期或隐藏下架。

### 3. 无状态隔离判题与强一致统计
- **判题彻底解耦**：`rhenium-judger` 不直连 PostgreSQL 或业务 Redis，测试点文件仅落盘、绝不入 Redis 缓存；支持 `fail_fast` 与 `all_cases` 评测模式，内部试编译接口采用常量时间令牌校验且未配置时 fail-closed 返回 503。
- **零倒扣幂等统计**：判题终态通过 `submission.judge_version` 单事务 CAS 抢占，防重入、防乱序覆盖；重判严禁 `-1` 反向扣减，一律基于 `submission` 事实表使用 `COUNT(*) FILTER` 在事务内幂等重算。
- **单快照查询与无损历史兼容**：题库与赛题的个人尝试状态（6 色状态标签）通过单 SQL `LATERAL LIMIT 1` 快照查询配合专用索引输出，不污染共享缓存；历史迁移的停用语言在评测列表与详情中无损展示原名称，同时不开放给新提交。

### 4. 现代化前后台体验与平滑数据迁移
- **简洁直观的 Classic 前后台**：提供六项判题比例条（零值/窄条居中状态色标签）、标签二次点击清除筛选、管理员一键导出排行榜已做/未做/全部 Excel、可视化监控仪表盘、比赛提交趋势与学生统计、批量用户导入/账号生成器（支持默认/自定义/服务端 10 位去易混字符随机密码）及分组化系统设置面板。
- **可复现的迁移与契约门禁**：内置编号化 PostgreSQL 迁移账本（`0001`–`0009`）与旧版 MySQL 到 PostgreSQL 迁移工具（含 HTML 题面转 Markdown 与样例转换）；根目录 `make check` / `make verify-contracts` / `make openspec-check` 一键校验代码、契约与规格一致性。

---

## 快速开始

```bash
# 1. 初始化本地环境（自动幂等补齐随机 JUDGER_INTERNAL_TOKEN）与前端依赖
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

## 目录结构

```text
Rhenium/
├── Makefile / justfile          # 根目录构建、契约同步、OpenSpec 与全栈质量门禁入口
├── .env.example                 # 环境变量与密钥注入模板
├── GLOSSARY.md                  # 全平台统一领域术语表
├── config/
│   ├── api.example.toml         # rhenium-api 非敏感部署与业务可调参数模板
│   ├── judger.example.toml      # rhenium-judger 独立部署配置模板
│   └── languages.toml           # 7 种启用判题语言与编译配置
├── contracts/                   # Rust 自动生成的 OpenAPI 3.1 与 ts-rs 共享契约
├── openspec/                    # OpenSpec 主规格（specs/）与归档变更（changes/archive/）
├── backend/                     # Rust Cargo Workspace
│   ├── Cargo.toml
│   ├── crates/                  # core / infra / auth / user / problem / contest / submission / monitor
│   └── apps/                    # rhenium-api (业务 API + 回调消费) & rhenium-judger (判题器)
├── frontend/                    # Vite+ + Vue 3 + TypeScript + PrimeVue + Tailwind CSS 前端
├── db/
│   ├── migrations/              # 编号化 PostgreSQL DDL（0001_init.sql 至 0009_system_config_revisions.sql）
│   ├── seed/                    # 幂等角色/权限/语言/系统配置种子 SQL
│   └── legacy-migration/        # 旧版 MySQL -> PostgreSQL 数据迁移与题面转换工具
├── deploy/
│   ├── nginx/                   # dev.conf / prod.conf 反向代理配置
│   ├── compose.infra.yml        # 本地底座（PostgreSQL + Redis + RabbitMQ + go-judge）
│   ├── compose.dev.yml          # 全栈开发环境编排
│   └── compose.prod.yml         # 生产全栈编排
├── docs/                        # 架构基线、需求规范、审计报告与各领域设计文档
└── scripts/
    ├── lib/                     # 数据库迁移与本地令牌幂等辅助脚本（env-token.sh 等）
    ├── bootstrap-dev.sh         # 本地环境与前端依赖初始化
    ├── infra-up.sh / .ps1       # 基础设施启动与按序幂等迁移
    ├── rhenium.sh / .ps1        # 开发检查、建库与运维工具箱
    ├── sync-contracts.sh        # 同步 Rust OpenAPI/TS -> frontend/src/api/generated/
    └── verify-contracts.sh      # 只读契约一致性校验（不改写工作区）
```

---

## 当前开发进度

> 契约与规格基线：**93 paths / 114 operations / 253 schemas**，**32** 份主 OpenSpec 规格，**20** 个已归档变更，**9** 个编号化数据库迁移（`0001`–`0009`）。

| 模块 | 状态 | 核心交付能力 |
| --- | --- | --- |
| `rhenium-core` / `rhenium-infra` / `rhenium-auth` | 已交付 | 统一 `ApiResponse` 与语义错误码、强类型 ID、HTTP 治理与 `trace_id`、编号迁移账本、17 族多实例分布式锁缓存与 `cache_epoch` / `session_revocation_outbox`、15 分钟接口权限缓存、纯 `HttpOnly` Cookie 会话与 38 项 RBAC 权限码 |
| `rhenium-user` | 已交付 | 登录/注册/首次改密、资料与过题榜、后台用户管理与批量导入（10 位去易混字符随机密码）、RBAC 角色权限、在线会话踢出、登录日志、IP 策略分页管理与批量导入、公告、工单（默认隐藏已关闭）、动态系统配置与全局功能开关、媒体上传 |
| `rhenium-problem` | 已交付 | 公开与管理题库（永久禁删、活跃竞赛锁、后台降序与创建/修改审计字段、单快照个人 6 态标记与 6 项统计）、标签与语言配置、测试点 CRUD/预览/流式下载/ZIP 导入导出、题目图片上传 |
| `rhenium-contest` | 已交付 | 竞赛大厅与三模式准入（永久禁删）、三级管理角色、赛内题单与限额覆写、单快照窗口内完成状态、语言交集校验、公告与一对一答疑、5 秒合并窗口 ACM/ICPC 实时排行榜（带缓存倒计时与身份信息）、比赛提交趋势与统计 |
| `rhenium-submission` + `judge.result` 消费者 | 已交付 | 练习/竞赛代码提交与 Redis 原子 Lua 限流、游标分页提交列表（含昵称与无损历史语言名）、精细可见性与进度轮询、4 范围审计重判与幂等统计重算、`judge.result` CAS 消费者与优雅停机 |
| `rhenium-judger` | 核心能力已交付 | 7 语言配置、Default/SPJ/Interactive 判题、Bearer `go-judge` 客户端、常量时间内部编译鉴权与 API 编译代理；[go-judge 主机隔离评审](docs/audit/go-judge-isolation-review.md)通过（自托管/教学/受控竞赛 Conditional GO；公网高对抗场景须使用独立判题 VM/主机） |
| `rhenium-monitor` | 已交付 | 系统组件（API/PG/Redis/RabbitMQ/存储/Judger）健康与指标监控、24h 趋势与今日分布总览、卡死提交看门狗、系统异常与操作审计日志查询/处置 |
| `frontend/`（Classic 前后台） | 已交付 | Vue 3 + TypeScript + PrimeVue + Tailwind CSS 完整落地前台与管理后台（含重做仪表盘、系统全局开关、IP 策略管理、用户批量导入/生成器、比赛统计与排行榜 Excel 导出）；尚余既有历史 `App.test.ts` 与部分旧 Playwright 用例待专项清理，`Dockerfile.{api,judger,frontend-dev,web}` 生产镜像构建未在本机 CI 验证 |

---

## 文档索引

- 领域术语与需求基线：[GLOSSARY.md](GLOSSARY.md) · [数据库结构与需求规范](docs/schema-and-requirements.md) · [仓库架构现状与已知债](docs/architecture.md)
- 基础设施与底座设计：[公共底座](docs/common-base-design.md) · [核心基础设施](docs/core-infrastructure-design.md) · [分布式缓存、锁与 15m 鉴权架构](docs/distributed-cache-and-authz-design.md) · [HTTP 治理与路由接缝](docs/http-governance-and-seams-design.md) · [认证、RBAC 与配置](docs/auth-rbac-and-config-design.md)
- 业务领域设计文档：[用户域核心](docs/user-domain-design.md) · [公告/工单/配置/上传](docs/user-domain-group-b-design.md) · [题目与测试点域](docs/problem-domain-design.md) · [竞赛与 ACM 排行榜域](docs/contest-domain-design.md) · [监控域](docs/monitor-domain-design.md) · [判题器域](docs/judger-domain-design.md)
- 架构决策记录：[无挂载判题器拓扑 ADR-0001](docs/adr/0001-stateless-judger-zero-mount-go-judge.md) · [go-judge 特权防御与工具链镜像 ADR-0002](docs/adr/0002-go-judge-privileged-defense-in-depth-and-toolchain-image.md)
- 判题隔离与部署安全审计：[go-judge 主机隔离评审](docs/audit/go-judge-isolation-review.md)
