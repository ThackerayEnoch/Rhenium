# Rhenium — Modern Online Judge Monorepo

**Rhenium** 是基于原 Distributed-OnlineJudge 逆向架构基线重构的新一代在线判题系统，采用 **跨语言 Polyglot Monorepo**：

- **后端 (`backend/`)**：Rust (`axum` + `tokio` + `sqlx`/PostgreSQL 16 + `redis`/`moka` + `lapin`/RabbitMQ + `utoipa` + `ts-rs`)
- **判题与沙箱**：独立异步 `rhenium-judger` + `go-judge` 隔离沙箱（Nginx + `rhenium-api` + `rhenium-judger` + `go-judge` 架构）
- **前端 (`frontend/`)**：单目录 **Vite+ (`vp`) + React 19 + TypeScript**（使用 `pnpm` 管理依赖）
- **契约共享 (`contracts/`)**：Rust 作为唯一事实来源自动生成 `openapi.json` 与 TS 枚举类型，前端生成强类型 SDK，零手工对齐

## 目录结构

```text
Rhenium/
├── justfile / Makefile         # 根目录一键构建、契约同步与全栈检查入口
├── .env.example                # 本地环境变量模板
├── contracts/                  # 共享 OpenAPI 3.1 与 ts-rs 产物（提交进 Git）
├── backend/                    # Rust Cargo Workspace
│   ├── Cargo.toml
│   ├── crates/                 # rhenium-core / infra / auth / user / problem / contest / submission / monitor
│   └── apps/                   # rhenium-api (业务 API) & rhenium-judger (判题服务)
├── frontend/                   # Vite+ + React + TypeScript 单目录前端
├── db/
│   ├── migrations/             # sqlx PostgreSQL 版本化 DDL（0001_init.sql 等）
│   ├── seed/                   # 幂等初始化 SQL
│   └── legacy-migration/       # 旧 MySQL / HustOJ 导数迁库工具目录
├── deploy/
│   ├── nginx/                  # dev.conf / prod.conf 反向代理配置
│   ├── compose.infra.yml       # 开发底座（PostgreSQL + Redis + RabbitMQ + go-judge）
│   └── compose.prod.yml        # 生产全栈编排
├── docs/
│   └── schema-and-requirements.md # 数据库结构与核心功能需求规范
└── scripts/
    ├── bootstrap-dev.sh        # 本地开发环境一键初始化
    └── sync-contracts.sh       # 一键同步 Rust OpenAPI/TS -> frontend/src/api/generated/
```

## 快速开始

```bash
# 1. 初始化环境与前端依赖
./scripts/bootstrap-dev.sh

# 2. 启动 PostgreSQL + Redis + RabbitMQ + go-judge
make dev-infra   # 或 just dev-infra

# 3. 同步前后端契约
make sync-contracts

# 4. 分别启动后端 API、判题机与前端 dev server
make dev-api
make dev-judger
make dev-web

# 5. 一键全栈构建（Rust release -> 契约同步 -> Vite+ check & build）
make build       # 或 just build
```
