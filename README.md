# ⚡ Rhenium

> 现代高性能在线判题系统（Online Judge），面向课程教学、日常刷题与高并发 ACM/ICPC 竞赛场景。

![Rust](https://img.shields.io/badge/Backend-Rust%20%2F%20Axum-orange?logo=rust&logoColor=white)
![Vue 3](https://img.shields.io/badge/Frontend-Vue%203%20%2F%20PrimeVue-42b883?logo=vuedotjs&logoColor=white)
![PostgreSQL](https://img.shields.io/badge/DB-PostgreSQL%2016-336791?logo=postgresql&logoColor=white)
![Redis](https://img.shields.io/badge/Cache-Redis%207-dc382d?logo=redis&logoColor=white)
![RabbitMQ](https://img.shields.io/badge/Queue-RabbitMQ-ff6600?logo=rabbitmq&logoColor=white)
![go-judge](https://img.shields.io/badge/Sandbox-go--judge-00add8?logo=go&logoColor=white)
![Docker](https://img.shields.io/badge/Deploy-Docker%20Compose-2496ed?logo=docker&logoColor=white)

---

## ✨ 核心功能

- 📚 **题库与练习**：支持 Markdown/LaTeX 题面、标签筛选、个人做题状态标记、测试点在线管理与 ZIP 批量导入导出。
- 🏆 **ACM/ICPC 竞赛**：支持公开 / 密码 / 名单三类准入、独立题单与限额覆写、赛内公告与一对一答疑、实时排行榜（支持榜单 Excel 导出）及提交趋势统计。
- ⚙️ **独立隔离判题**：无状态判题节点对接 `go-judge` 沙箱，支持 C/C++（含 O2）、Python 3、Java 17、Rust、Go 等多语言及 `Default` / `SPJ` / `Interactive` 判题与多范围重判。
- 🛡️ **安全与权限控制**：基于 `HttpOnly` Cookie 会话与细粒度 RBAC 权限管理，内置全站登录墙、IP 白名单策略、在线会话踢出、登录审计日志与后台全局功能开关；核心数据永久禁删，仅支持禁用或下架。
- 🖥️ **一体化前后台**：包含前台门户（首页、题库、评测、竞赛、排行榜、反馈、个人中心）与管理后台（监控仪表盘、用户批量导入/生成、站点品牌与轮播图配置、异常与审计日志）。
- 🔄 **旧站平滑迁移**：内置旧版 HustOJ / MySQL 数据与题面迁移工具，以及旧系统登录兼容开关。

---

## 🛠️ 技术栈

| 层级 | 核心技术 | 说明 |
| --- | --- | --- |
| 🦀 **后端 API** | Rust · Axum · SQLx · Tokio | 高并发业务编排、分布式缓存、权限治理与 OpenAPI 契约导出 |
| 📦 **判题沙箱** | `rhenium-judger` · `go-judge` · RabbitMQ | 异步队列削峰，判题端无状态隔离部署，不直连业务数据库 |
| 🎨 **前端界面** | Vue 3 · TypeScript · PrimeVue · Tailwind CSS · Vite+ | 响应式明暗主题，支持现代 ESM + Legacy 双产物构建兼容 |
| 🗄️ **数据与代理** | PostgreSQL 16 · Redis 7 · Nginx | 强一致事务存储、缓存与限流、反向代理与静态资源托管 |

---

## 🚀 快速部署

推荐使用 Docker Compose 一键编排生产全栈（Nginx + API + 判题器 + 沙箱 + 数据库/缓存/队列）：

```bash
# 1. 复制生产环境变量模板并修改密码与随机令牌
cp .env.prod.example .env.prod.local

# 2. 启动全部服务
docker compose --env-file .env.prod.local -f deploy/compose.prod.yml up -d --build
```

> ⚠️ **安全提示**：自托管教学与受控竞赛可直接单机部署；面向公网高对抗竞赛场景，建议将 `rhenium-judger` 与 `go-judge` 部署在独立主机或虚拟机中。

----

## 📁 目录概览

```text
Rhenium/
├── backend/          # Rust 后端服务（rhenium-api / rhenium-judger 与各业务模块）
├── frontend/         # Vue 3 + PrimeVue 前后台应用
├── contracts/        # 自动生成的 OpenAPI 契约
├── config/           # 服务与判题语言配置模板
├── db/               # PostgreSQL 迁移脚本、种子数据与旧站迁移工具
├── deploy/           # Docker Compose 编排、Dockerfile 与 Nginx 配置
└── docs/             # 架构设计、领域说明与安全评审文档
```

---

## 📚 相关文档

- 📖 [领域术语表](GLOSSARY.md) · [需求与数据库基线](docs/schema-and-requirements.md) · [系统架构概览](docs/architecture.md)
- 🔐 [判题沙箱安全评审](docs/audit/go-judge-isolation-review.md)
