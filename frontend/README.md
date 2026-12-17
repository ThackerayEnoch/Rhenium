# Rhenium 前端

当前 Vue 3 + TypeScript + PrimeVue 前端已接入 V01–V04 业务。Classic 界面按新 V00 直接迁入旧 Distributed OnlineJudge 实际挂载的视图与依赖，先对照导航和壳层，再逐页恢复。Rhenium OpenAPI、应用路由及权限规格继续定义业务。

从[重构手册](docs/README.md)进入，执行前查看[进度](docs/progress.md)、[分批方案](docs/roadmap.md)和当前 OpenSpec Change。V01 验收记录见 [v01.md](docs/v01.md)。

## 开发与验证

继续使用本项目锁定的 Node/pnpm 和 Vite+ 命令。PrimeVue 4.5.5 / Aura 1.2.5 负责首期 UI；Vue 3.5.47、Vue Router 4.6.5 和 Vite Vue 插件版本见 [V01 报告](docs/v01.md)。

HTTP 请求使用 `src/api/` 中的 `openapi-fetch` 客户端及生成类型 `src/api/generated/schema.d.ts`。生成物只读；在仓库根目录使用 `make verify-contracts` 校验。
