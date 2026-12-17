# Rhenium 前端

React 19、严格 TypeScript、Vite+、TanStack Query、Tailwind CSS 和 openapi-fetch。认证与会话已接入真实 API，见 [B02 报告](docs/b02.md)。首个主题 `classic` 以旧 Vue 站点为视觉参照。

从[重构文档](docs/README.md)进入，执行前先看[进度](docs/progress.md)和[分批方案](docs/roadmap.md)。

## 本地开发

在 `Rhenium/frontend` 使用 CI 对应的 Node 和 [package.json](package.json) 锁定的 pnpm 12.23.0。

```sh
pnpm install --frozen-lockfile
pnpm dev
```

开发服务默认端口为 5173。[Vite 配置](vite.config.ts)将 `/api` 和 `/health` 代理到 `http://127.0.0.1:8080`，可用 `VITE_PROXY_TARGET` 调整。真实业务联调需要另行启动 API 及对应依赖。

```sh
pnpm check
pnpm exec tsc --noEmit
pnpm test
pnpm build
```

请求使用 [API 客户端](src/api/client.ts)与[生成类型](src/api/generated/schema.d.ts)，路径已经包含 `/api`。在 `Rhenium/` 运行 `make verify-contracts` 只读校验契约。不要手改生成文件。

## 浏览器验收

`/login`、`/register`、`/change-password` 在开发和生产模式均调用真实认证接口，联调请使用测试账号。需要启动 Rhenium API 及其依赖。注册受公开配置 `auth.policy` 控制。首页公告、题库和管理列表仍使用开发样例，访问后台预览需要对应权限。

已安装 Chrome 的 Linux 主机可运行 `PLAYWRIGHT_CHANNEL=chrome pnpm run test:e2e`。使用 Playwright 自带 Chromium 时先执行 `pnpm exec playwright install chromium`，再运行 `pnpm run test:e2e`。测试自动启动或复用本机 5186 端口的开发服务。
