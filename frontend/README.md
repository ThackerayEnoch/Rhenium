# Rhenium 前端

前端 V01 已实现：原 React 运行时代码已移除，现为 Vue 3 + TypeScript + PrimeVue classic 基础壳层。业务页面仍按 V02–V09 逐批迁移；当前首页明确标注未迁移业务，不使用模拟数据。旧 Distributed OnlineJudge Vue 项目只作为功能与视觉参照，Rhenium OpenAPI、后端路由和权限规格才是行为依据。

从[重构手册](docs/README.md)进入，执行前查看[进度](docs/progress.md)、[分批方案](docs/roadmap.md)和当前 OpenSpec Change。V01 验收记录见 [v01.md](docs/v01.md)。

## 开发与验证

继续使用本项目锁定的 Node/pnpm 和 Vite+ 命令。PrimeVue 4.5.5 / Aura 1.2.5 负责首期 UI；Vue 3.5.47、Vue Router 4.6.5 和 Vite Vue 插件版本见 [V01 报告](docs/v01.md)。

HTTP 请求使用 `src/api/` 中的 `openapi-fetch` 客户端及生成类型 `src/api/generated/schema.d.ts`。生成物只读；在仓库根目录使用 `make verify-contracts` 校验。
