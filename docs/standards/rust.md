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

工具配置统一收口于 `backend/rustfmt.toml`、`backend/clippy.toml`、`backend/.config/nextest.toml` 与 `backend/deny.toml`；新增依赖需通过 `cargo deny check advisories bans sources` / `cargo audit` 漏洞与来源复核（本项目不在自动检查中执行许可证扫描），`cargo machete` 仅用于审阅冗余依赖而不自动删改清单，`cargo-llvm-cov` 需本地安装 `llvm-tools-preview` 后用于覆盖率采集。

`make fmt-check` is a strict, non-writing local check. Use `./scripts/rust-check.sh --check` for a non-writing format step in the full suite. The default script mode can rewrite Rust files; run it only when you intend to format the workspace and review that diff separately. The script does not change how CI handles formatting differences.

## Design and safety

- Respect workspace lints: no unsafe, panic paths, `unwrap`/`expect` in production, `todo!`, `unimplemented!`, or `dbg!`.
- Handlers extract/validate transport input, enforce access policy, call application/service logic, and return shared response types. Keep business orchestration out of `rhenium-core`; avoid growing the API binary into a business-logic container.
- Use typed IDs, structured errors, parameterized SQL, bounded concurrency, explicit timeouts, and no blocking operations across async work.
- Add focused unit/integration tests for authorization, transaction boundaries, idempotency, scoring, cache invalidation, and error-to-HTTP mapping.
- Do not claim test coverage merely because code compiles or generated binding tests run.
