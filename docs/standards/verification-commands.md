# 验证命令

从 `Rhenium/` 运行，执行定义见 [Makefile](../../Makefile)。按变更选择检查，完整质量门禁包括 `make check`、`make fmt-check` 和两项 OpenSpec 校验。局部复审可以先跑相关测试，须区分局部验证和完整门禁。纯治理文档检查链接、引用、规则覆盖和差异。不得因本次只查文档而免除业务变更原有门禁。

| 场景 | 命令 | 覆盖与注意事项 |
| --- | --- | --- |
| 综合检查 | `make check` | 工作区 Clippy 全目标 `-D warnings`、Rust 测试、契约只读比对、前端 check/test。已含 `make verify-contracts`，无须重复 |
| Rust 格式 | `make fmt-check` | 独立硬门禁，只检查不回写。失败必须报告，不能归作既有债务跳过 |
| 活动 Change 与主规格 | `make openspec-validate` | 等价于 `pnpm exec openspec validate --all --strict` |
| 已归档 Change | `make openspec-archived` | 等价于 `pnpm exec openspec validate --archived`。`pnpm exec openspec status` 仅看进度 |
| 仅验证契约 | `make verify-contracts` | [验证脚本](../../scripts/verify-contracts.sh)导出临时 OpenAPI、ts-rs 和前端绑定，比对仓库生成物，不回写 |
| 显式更新契约 | `make sync-contracts` | **写入**。实现方变更 DTO、路由、错误码后运行，审查生成差异并验证。普通验证及只读审计不运行 |
| 加强后端检查 | `make rust-check` | 等价于 `./scripts/rust-check.sh --check`。裸 `./scripts/rust-check.sh` 与 `make rust-check-write` 会格式化，仅在有意改写时运行并复查差异 |
| 需要构建产物 | `make build` | release 后端、契约比对、前端检查与构建。不能代替测试或镜像验证 |

## Rust 依赖门禁

Rust 命令从 `backend/` 运行或明确指定 `--manifest-path backend/Cargo.toml`。新增、升级 crate 前，或改动 `backend/Cargo.toml`、`backend/Cargo.lock`、`backend/deny.toml` 时，必须执行 `cargo deny check all` 和 `cargo audit`，按 [Rust 规范](rust.md)审阅结果。无外网或共享 advisory-db 锁只读时，可复制本地缓存到 `/tmp`，针对副本运行离线或 `--no-fetch` 检查，注明快照 revision。

## 记录

逐项记录命令、退出状态、环境与工具版本、缺失测试、未执行原因及风险。区分基线问题和本次回归。检查最终 Git 差异，确认验证未改写生成物。某项失败导致后续步骤没有执行时，明确列出未运行项。
