# Rust Standards

## Workspace and commands

The workspace is `backend/Cargo.toml`; lockfile is `backend/Cargo.lock`. CI and local commands must use `cd backend` or `--manifest-path backend/Cargo.toml`, and use `--locked` for reproducible validation.

```bash
cargo fmt --manifest-path backend/Cargo.toml --all -- --check
cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings
cargo check --manifest-path backend/Cargo.toml --workspace --all-targets --locked
cargo nextest run --manifest-path backend/Cargo.toml --workspace --locked
./scripts/rust-check.sh         # 自动格式化并复查，再运行后端综合检测
./scripts/rust-check.sh --check # 不改写格式，运行同样的后端综合检测
```

工具配置统一收口于 `backend/rustfmt.toml`、`backend/clippy.toml`、`backend/.config/nextest.toml` 与 `backend/deny.toml`；新增依赖需通过 `cargo deny check all` / `cargo audit` 漏洞、许可证与来源复核，`cargo machete` 仅用于审阅冗余依赖而不自动删改清单，`cargo-llvm-cov` 需本地安装 `llvm-tools-preview` 后用于覆盖率采集。

`make fmt-check` is a strict, non-writing local check. Use `./scripts/rust-check.sh --check` for a non-writing format step in the full suite. The default script mode can rewrite Rust files; run it only when you intend to format the workspace and review that diff separately. The script does not change how CI handles formatting differences.

## 生产代码与异步边界

- 遵守 `[workspace.lints]` 和 Clippy `-D warnings`。`backend/crates/`、`backend/apps/` 业务代码禁止 `.unwrap()`、`.expect()`、`panic!()`、`todo!()`、`unimplemented!()`、`dbg!()`、`unsafe`。仅 `#[cfg(test)]` 单元测试允许 `.unwrap()`、`.expect()`。业务错误经 `?` 转为 `rhenium_core::AppError`，用 [ErrorCode](../../backend/crates/rhenium-core/src/error.rs)，不返回数字码或裸 HTTP 状态。
- DTO 和 Service 边界优先用 `UserId`、`ProblemId`、`ContestId`、`SubmissionId`、`NoticeId`、`IssueId` 等 Newtype。
- 异步代码禁止重阻塞 `std::fs`、`std::thread::sleep` 或跨 `.await` 持有 `std::sync::MutexGuard`。外部 HTTP 与 `go-judge` 调用须显式超时并用 `Semaphore` 限并发。
- `await_holding_lock`、`disallowed_methods` 按 deny 执行。[Clippy 配置](../../backend/clippy.toml) 禁用 `std::thread::sleep`、`std::env::{set_var,remove_var}`、`std::process::exit`、`std::mem::{transmute,forget}`。

## 分层和职责

- 业务 crate 间禁止相互依赖。跨域编排与 `judge.result` 落库归 `apps/rhenium-api` 专用应用模块，禁止塞进 `main.rs` 或 `rhenium-core`。`rhenium-judger` 的工作区内部依赖仅限 `rhenium-core` 与 `rhenium-infra`，不依赖数据库或 `rhenium-submission` 等业务 crate。共享消息类型归 `rhenium-core`。
- Axum Handler 仅提取、校验参数，检查权限，调用业务函数并返回 `AppResult<ApiResponse<T>>`。内部服务和数据访问返回 `AppResult<T>`。涉及 SQL、投影、缓存或 HTTP 时遵循[数据与 API 规范](database-and-api.md)。
- crate 内按子能力垂直组织目录，避免单文件膨胀。优先 `pub async fn` 和显式传参，无多实现或测试替身需求时不引入单实现 `trait`。按[测试要求](security-and-testing.md)覆盖关键行为。

## 依赖审查

新增或升级依赖前审查漏洞公告、许可证和来源。不得无说明引入多余或高风险依赖。临时豁免 RustSec 公告必须在 `backend/deny.toml` 记录可达性、影响面、上游约束与复审截止日期。定期运行 `cargo machete`，人工确认后再清理。强制检查触发条件与离线流程见[验证命令](verification-commands.md)。

## Test placement and configuration boundaries

Use Option A for tests. Black-box behavior, contract, and integration tests belong in `tests/`. Short white-box tests up to 150 lines may remain in an inline `#[cfg(test)]` module. Longer white-box modules belong in a sibling `*_tests.rs` file or `module/tests.rs` while retaining private access through a child module.

Configuration has three layers. Deployment and business static tunables belong in the checked-in service TOML examples and use `env > TOML > default` precedence without secrets or internal engineering constants. Credentials and deployment-specific overrides belong in environment variables. Future operational hot edits belong in PostgreSQL `system_config`.
