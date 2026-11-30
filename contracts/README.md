# Shared API Contracts (`contracts/`)

本目录保存由 Rust 后端自动导出的契约产物，并直接提交至 Git：

- `openapi.json`：由 `rhenium-api` 的 `gen_openapi` 二进制导出的全量 OpenAPI 3.1 文档；
- `ts/`：由 `ts-rs` 从 `rhenium-core` 等基础 Crate 导出的强类型定义（如 `ErrorCode.ts`、`ApiResponse.ts`）。

## 刷新方式

在仓库根目录执行：

```bash
./scripts/sync-contracts.sh
# 或 just sync-contracts / make sync-contracts
```

拉取仓库后无需每次重编 Rust 即可直接启动前端开发；修改 DTO / 路由 / `ErrorCode` 后执行 `sync-contracts` 同步本目录与 `frontend/src/api/generated/`。
