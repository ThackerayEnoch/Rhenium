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

## Design and safety

- Respect workspace lints: no unsafe, panic paths, `unwrap`/`expect` in production, `todo!`, `unimplemented!`, or `dbg!`.
- Handlers extract/validate transport input, enforce access policy, call application/service logic, and return shared response types. Keep business orchestration out of `rhenium-core`; avoid growing the API binary into a business-logic container.
- Use typed IDs, structured errors, parameterized SQL, bounded concurrency, explicit timeouts, and no blocking operations across async work.
- Add focused unit/integration tests for authorization, transaction boundaries, idempotency, scoring, cache invalidation, and error-to-HTTP mapping.
- Do not claim test coverage merely because code compiles or generated binding tests run.

## Module structure and Rust idioms

- **Workspace & judge decoupling**: Keep the 6 domain crates decoupled from one another. Orchestrate cross-domain flows (contest submission, rejudge, and `judge.result` persistence) in dedicated application modules under `apps/rhenium-api` rather than `main.rs` or `rhenium-core`. `rhenium-judger` is a stateless worker that must not connect to PostgreSQL or depend on domain HTTP crates (`rhenium-submission`, etc.); shared queue contracts (`JudgeTaskMessage`, `JudgeResultMessage`) live in `rhenium-core`.
- **Vertical slicing inside a crate**: Split growing crates by sub-capability directories (e.g., `problem/`, `testcase/`, `stats.rs`) instead of cramming dozens of endpoints into a single file.
- **Idiomatic Rust**: Prefer `pub async fn` with explicit state/connection arguments over single-implementation `trait` wrappers. Return `AppResult<T>` from internal functions and reserve `AppResult<ApiResponse<T>>` for HTTP boundary handlers.
- **Query projections vs. write ownership**: Do not place full-table structs in `rhenium-infra` or maintain full-table POJOs. Use compact query-specific `sqlx::FromRow` structs (optionally also deriving `Serialize` and `utoipa::ToSchema` when no sensitive fields are included; use private `FromRow` structs when filtering credentials/internal columns). Read-only `JOIN` queries are permitted in consuming crates; mutations and cache invalidations stay in the single owning crate and compose via `&mut sqlx::Transaction`.

## Test placement and configuration boundaries

Use Option A for tests. Black-box behavior, contract, and integration tests belong in `tests/`. Short white-box tests up to 150 lines may remain in an inline `#[cfg(test)]` module. Longer white-box modules belong in a sibling `*_tests.rs` file or `module/tests.rs` while retaining private access through a child module.

Configuration has three layers. Deployment and business static tunables belong in the checked-in service TOML examples and use `env > TOML > default` precedence without secrets or internal engineering constants. Credentials and deployment-specific overrides belong in environment variables. Future operational hot edits belong in PostgreSQL `system_config`.
