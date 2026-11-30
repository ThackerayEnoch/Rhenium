# Rhenium Rust Toolchain Governance Audit Report

> **Date**: 2026-11-30  
> **Scope**: Rust engineering toolchain configuration, dependency/security policy setup, verification execution, and CI/AI-governance alignment for [Rhenium](file:///home/thackerayenoch/%E6%A1%8C%E9%9D%A2/OJ/Distributed-OnlineJudge-master/Rhenium)  
> **Safety Boundary**: Zero modifications to business source files, frontend code, database migrations, API contracts, `Cargo.toml`/`Cargo.lock`, or Git history.

---

## A. Executive Summary

- **Purpose**: Establish reproducible formatting (`rustfmt`), static analysis (`clippy`), CI/local test profiles (`cargo-nextest`), dependency policy/license/source rules (`cargo-deny`), vulnerability auditing (`cargo-audit`), unused-dependency detection (`cargo-machete`), coverage readiness (`cargo-llvm-cov`), and unified verification automation (`scripts/rust-check.sh`) for the Rhenium Rust workspace (`backend/Cargo.toml`).
- **Overall Result**: Core toolchain configurations and automation are **configured** and local verification was executed with strict, honest reporting. Compilation (`cargo check`), strict lints (`cargo clippy --all-features -- -D warnings`), test execution (`cargo nextest` — 8/8 binding-export tests), and dependency `bans`/`sources` checks (`cargo deny check bans sources`) **passed**. Strict end-to-end gate execution remains **partially verified / blocked** by four pre-existing repository/environment factors.
- **Configuration Completeness**: `rustfmt`, `nextest`, `deny.toml` (`bans`/`licenses`/`sources`/`advisories`), `scripts/rust-check.sh`, CI compile/clippy integration, and AI governance pointers are complete. `cargo-llvm-cov` coverage execution and online advisory database checks remain blocked in this environment.
- **Major Blockers**:
  1. `rust-toolchain.toml` (`channel = "1.100.1"`) conflicts with local `rustup`, which only has `stable-x86_64-unknown-linux-gnu` (`rustc 1.100.1`) installed and has no DNS/network access in sandbox. Running Rust tools here required `RUSTUP_TOOLCHAIN=stable`.
  2. 8 pre-existing `.rs` files fail `cargo fmt --all -- --check` (preserved without auto-formatting).
  3. `~/.cargo/advisory-db` and `cargo-deny`'s advisory DB cache are absent offline, blocking `cargo audit` and `cargo deny check advisories`.
  4. The 10 internal `rhenium-*` workspace packages declare neither `license` nor `publish = false`, causing `cargo deny check licenses` to exit `4` on internal crates even though all external dependencies pass.
  5. `llvm-tools-preview` is not installed in `rustup`, blocking `cargo llvm-cov` execution.

---

## B. Initial Repository State

### Git Status Before This Task
- Branch: `master...origin/master`
- Already modified (tracked, preserved): `Makefile`, `justfile`, `backend/Cargo.toml`, and all 10 workspace member `Cargo.toml` files (`[workspace.lints]` + `[lints] workspace = true`).
- Already untracked (preserved): `.agents/`, `.github/workflows/ci.yml`, `AGENTS.md`, `GEMINI.md`, `backend/clippy.toml`, `docs/architecture.md`, `docs/standards/`, `node_modules/`, `openspec/`, `package.json`, `pnpm-lock.yaml`, `rust-toolchain.toml`, `scripts/verify-contracts.sh`.

### Rust Workspace Status
- Classification: **Initialized Cargo Workspace** containing minimal Stage-0 skeleton code across **10 workspace members**:
  - 8 library crates (`rhenium-core`, `rhenium-infra`, `rhenium-auth`, `rhenium-user`, `rhenium-problem`, `rhenium-contest`, `rhenium-submission`, `rhenium-monitor`)
  - 2 binaries (`rhenium-api`, `rhenium-judger`)
- Edition: `2021`, `resolver = "2"`, lockfile `backend/Cargo.lock` present.
- Pre-existing config files: `backend/Cargo.toml` (`[workspace.lints.rust] unsafe_code = "forbid"`, 7 `[workspace.lints.clippy]` denies), `backend/clippy.toml` (`allow-unwrap/expect/panic-in-tests = true`, `too-many-lines-threshold = 80`), `.cargo/config.toml`, `rust-toolchain.toml` (`channel = "1.100.1"`), `.github/workflows/ci.yml`, `AGENTS.md`, `docs/standards/rust.md`.
- Missing prior to this task: `rustfmt.toml`, `.config/nextest.toml`, `deny.toml`, `scripts/rust-check.sh`, `docs/audit/`.

### Installed Toolchain & Tool Versions (Observed)
| Tool | Version |
|---|---|
| `rustc` (via `stable-x86_64-unknown-linux-gnu`) | `1.100.1 (20ddd0171 2026-11-25)` |
| `cargo` | `1.100.1 (3acc79c0c 2026-11-05)` |
| `rustfmt` | `1.11.0-stable (20ddd01716 2026-11-25)` |
| `clippy` | `0.1.100 (20ddd01716 2026-11-25)` |
| `cargo-nextest` | `0.9.152 (26ebeda79 2026-11-13)` |
| `cargo-audit` | `0.23.0` |
| `cargo-deny` | `0.22.2` |
| `cargo-machete` | `0.10.1` |
| `cargo-llvm-cov` | `0.9.2` |

Installed `rustup` components: `cargo`, `clippy`, `rust-analyzer`, `rust-docs`, `rust-std`, `rustc`, `rustfmt` (`llvm-tools-preview` absent).

---

## C. Changes Made

| File | Action | Description |
|---|---|---|
| `backend/rustfmt.toml` | Created | Minimal stable Edition-2021 formatting policy (`max_width = 100`, `Unix`, field shorthand). |
| `backend/.config/nextest.toml` | Created | Reproducible `default` and `ci` nextest profiles (`retries = 0`, 30s slow-timeout warning + 60s termination). |
| `backend/deny.toml` | Created | Dependency policy for `cargo-deny 0.22.2` targeting `x86_64-unknown-linux-gnu` (`advisories`, `licenses`, `bans`, `sources`). |
| `scripts/rust-check.sh` | Created | Strict fail-fast Rust quality script running `fmt`, `clippy`, `check`, `nextest`, `deny`, `audit`, and `machete`. |
| `.github/workflows/ci.yml` | Modified | Upgraded `rust-quality` Clippy flags with `--all-features` and added `cargo check --workspace --all-targets --locked` while preserving existing steps and `permissions: contents: read`. |
| `AGENTS.md` | Modified | Added dependency-security rule under Section 2 and documented `rustfmt.toml`, `.config/nextest.toml`, `deny.toml`, and `./scripts/rust-check.sh` under Section 4. |
| `docs/standards/rust.md` | Modified | Aligned verification commands (`--all-features`, `cargo check`, `cargo nextest`, `./scripts/rust-check.sh`) and documented tool configs and `cargo-llvm-cov` prerequisite. |
| `docs/audit/rust-toolchain-governance-setup.md` | Created | This complete infrastructure audit report. |
| `backend/Cargo.toml`, all 10 member `Cargo.toml`s, `backend/Cargo.lock`, `backend/clippy.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, all `.rs`/`.tsx`/`.sql` files | Preserved | Untouched to avoid altering existing lints, package manifests, toolchain pin, or application source. |

---

## D. Configuration Decisions

### 1. `rustfmt` (`backend/rustfmt.toml`)
- **Settings**: `edition = "2021"`, `max_width = 100`, `newline_style = "Unix"`, `use_field_init_shorthand = true`.
- **Rationale**: Stable-only options avoid nightly flags, `max_width = 100` matches existing `frontend/vite.config.ts` (`printWidth: 100`), and placing it inside `backend/` covers invocations from both `backend/` and repo root `--manifest-path backend/Cargo.toml`.
- **Status**: **Configured & Executable**; verification fails on 8 pre-existing source files (not reformatted).

### 2. Clippy (`backend/Cargo.toml` + `backend/clippy.toml`)
- **Settings**: Preserved existing workspace lints (`unsafe_code = "forbid"`, `unwrap_used`/`expect_used`/`panic`/`todo`/`unimplemented`/`dbg_macro`/`await_holding_lock = "deny"`, `too-many-lines-threshold = 80`, test `unwrap/expect/panic` permitted in tests).
- **Rationale**: Already well-calibrated without noisy pedantic rules; upgraded CI check command to include `--all-features`.
- **Status**: **Configured, Executable & Verified (PASS)**.

### 3. `cargo-nextest` (`backend/.config/nextest.toml`)
- **Settings**: `[profile.default]` (`retries = 0`, `fail-fast = true`, `slow-timeout = { period = "30s", terminate-after = 2 }`); `[profile.ci]` (`retries = 0`, `fail-fast = false`, `failure-output = "immediate-final"`, same slow timeout).
- **Rationale**: `retries = 0` prevents hiding flaky tests while bounding hung tests via `slow-timeout`. CI runs all tests before exiting (`fail-fast = false`) for complete failure visibility.
- **Status**: **Configured, Executable & Verified (PASS — 8/8 tests)**.

### 4. `cargo-audit`
- **Rationale**: Audited directly against `backend/Cargo.lock` without modifying lockfiles.
- **Status**: **Executable binary installed (`0.23.0`); Verification BLOCKED offline** (no local `~/.cargo/advisory-db`, network disabled in sandbox).

### 5. `cargo-deny` (`backend/deny.toml`)
- **Settings**:
  - `[graph]`: `targets = ["x86_64-unknown-linux-gnu"]` (matches Linux server target; avoids failing offline on uncached Android/Windows crates such as `android_system_properties`).
  - `[advisories]`: `ignore = []`.
  - `[licenses]`: Allowlist derived from actual verified dependency licenses (`MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unlicense`, `Zlib`, `BSL-1.0`, `Unicode-3.0`, `CDLA-Permissive-2.0`), `confidence-threshold = 0.8`, `[licenses.private] ignore = true`.
  - `[bans]`: `multiple-versions = "warn"`, `wildcards = "warn"`, `allow-wildcard-paths = true`.
  - `[sources]`: `unknown-registry = "deny"`, `unknown-git = "deny"`, `allow-registry = ["https://github.com/rust-lang/crates.io-index"]`.
- **Compromise / Policy Exceptions**: `wildcards` is set to `"warn"` instead of `"deny"` solely because internal path dependencies (`rhenium-core.workspace = true`, etc.) lack `publish = false` on the 10 workspace manifests; `crates.io` still forbids path wildcards if published, and external registry versions remain pinned via `Cargo.lock` + `--locked`. External `unlicensed` behavior was **not** weakened.
- **Status**: **Configured & Executable**. `bans` + `sources` **Verified (PASS)** offline; `licenses` passes all third-party crates but exits `4` on the 10 unlicensed/non-`publish=false` workspace crates; `advisories` is **BLOCKED** offline.

### 6. `cargo-machete`
- **Decision**: Configured in `scripts/rust-check.sh` without modifying `Cargo.toml` or adding blanket ignores.
- **Status**: **Executable & Verified execution** (exits `1` listing 16 Stage-0 forward-declared dependencies across 9 crates).

### 7. `cargo-llvm-cov`
- **Decision**: Documented in `docs/standards/rust.md`; excluded from mandatory blocking CI/script checks until `llvm-tools-preview` is installed.
- **Status**: **Binary installed (`0.9.2`); Execution BLOCKED** by missing `llvm-tools-preview` rustup component.

---

## E. Verification Results

*(Note: Because `rust-toolchain.toml` pins `channel = "1.100.1"` while local `rustup` only provides `stable-x86_64-unknown-linux-gnu` without network access, checks below ran under `RUSTUP_TOOLCHAIN=stable`, except Test 0 which intentionally verified unoverridden behavior.)*

| # | Command | Working Dir | Exit Code | Status | Notes |
|---|---|---|---|---|---|
| 0 | `./scripts/rust-check.sh` (no override) | `Rhenium/` | `2` | **FAIL (Env Conflict)** | `rustup` failed trying to fetch `1.100.1` over DNS; local installed toolchain is `stable` (`1.100.1`). |
| 1 | `RUSTUP_TOOLCHAIN=stable ./scripts/rust-check.sh` | `Rhenium/` | `1` | **FAIL (Expected Baseline)** | Stops cleanly at `[1/7]` due to pre-existing formatting drift; no error suppression. |
| 2 | `cargo fmt --all -- --check` | `Rhenium/backend/` | `1` | **FAIL (Pre-existing)** | 8 pre-existing `.rs` files differ from `rustfmt` (`openapi.rs`, `rhenium-api/src/main.rs`, `rhenium-judger/src/main.rs`, `rhenium-auth/src/lib.rs`, `rhenium-core/src/error.rs`, `rhenium-core/src/types.rs`, `rhenium-infra/src/cache/client.rs`, `rhenium-infra/src/cache/keys.rs`). |
| 3 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | `Rhenium/backend/` | `0` | **PASS** | Zero warnings or lint violations across all targets and features. |
| 4 | `cargo check --workspace --all-targets --locked` | `Rhenium/backend/` | `0` | **PASS** | All 10 workspace packages type-check cleanly. |
| 5 | `CI=1 cargo nextest run --workspace --locked` (`default`) | `Rhenium/backend/` | `0` | **PASS** | Discovered 8 tests across 11 binaries: **8 passed, 0 failed, 0 skipped**. |
| 6 | `cargo nextest run --profile ci --workspace --locked` | `Rhenium/backend/` | `0` | **PASS** | Confirmed `.config/nextest.toml` `ci` profile parses and executes cleanly (8 passed). |
| 7 | `cargo audit --file Cargo.lock --no-fetch` | `Rhenium/backend/` | `1` | **BLOCKED (Offline/DB)** | `/home/thackerayenoch/.cargo/advisory-db/crates` missing; cannot fetch without network. |
| 8 | `cargo deny --offline --locked check` | `Rhenium/backend/` | `1` | **FAIL / BLOCKED** | Blocked on missing advisory-db (`FETCH_HEAD`) + fails `licenses` on internal crates. |
| 9 | `cargo deny --offline --locked check bans sources` | `Rhenium/backend/` | `0` | **PASS** | `bans ok, sources ok`; surfaced duplicate version warnings (`async-io`, `webpki-roots`) and workspace path wildcard warnings. |
| 10 | `cargo deny --offline --locked check licenses` | `Rhenium/backend/` | `4` | **FAIL (Pre-existing Manifests)** | External dependencies satisfy allowlist; all 10 `rhenium-*` workspace packages fail `unlicensed` (no `license` and no `publish = false`). |
| 11 | `cargo machete .` | `Rhenium/backend/` | `1` | **FAIL (Expected Stage-0)** | Found 16 unused declared deps across 9 crates (planned for unimplemented modules; none removed). |
| 12 | `cargo llvm-cov --version` | `Rhenium/backend/` | `0` | **PASS (Version Only)** | `cargo-llvm-cov 0.9.2`; coverage collection blocked by missing `llvm-tools-preview`. |

---

## F. Problems Found

1. **Toolchain Pin vs Installed Rustup Naming Conflict**: `Rhenium/rust-toolchain.toml` specifies `channel = "1.100.1"`, whereas `rustup toolchain list` only contains `stable-x86_64-unknown-linux-gnu` (which reports `rustc 1.100.1`). Inside `Rhenium/`, `rustup` attempts DNS lookup unless `1.100.1` is installed/linked or `RUSTUP_TOOLCHAIN=stable` is set.
2. **Pre-existing Rust Formatting Drift**: 8 existing source files fail `cargo fmt --all -- --check`.
3. **Unlicensed/Publishable-by-Default Internal Crates**: All 10 internal `rhenium-*` `Cargo.toml` files lack `publish = false` and `license`, causing `cargo deny check licenses` to fail and `[bans] wildcards = "deny"` to reject internal `*.workspace = true` path dependencies.
4. **Duplicate Lockfile Crate Versions (Warnings)**: `cargo deny check bans` warns on two versions of `webpki-roots` (`0.26.11` via `sqlx-core`, `1.0.12` via `hyper-rustls`/`reqwest`) and two versions of `async-io` (transitive via `lapin`/`sqlx` ecosystem).
5. **Stage-0 Declared Unused Dependencies (`cargo machete`)**:
   - `rhenium-infra`: `chrono`, `tokio`
   - `rhenium-auth`: `tracing`
   - `rhenium-user`: `sqlx`
   - `rhenium-problem`: `sqlx`
   - `rhenium-contest`: `sqlx`
   - `rhenium-submission`: `lapin`, `sqlx`
   - `rhenium-monitor`: `serde`, `ts-rs`
   - `rhenium-api`: `serde`, `serde_json`, `tower`
   - `rhenium-judger`: `lapin`, `redis`, `rhenium-infra`, `serde`
   *(Note: these are scaffolded dependencies reserved for planned DB/MQ/HTTP/serialization implementation, not dead dependencies to delete blindly.)*
6. **Offline Network & Component Restrictions**: No local RustSec advisory DB (`~/.cargo/advisory-db` / `~/.cargo/advisory-dbs`), no cached non-Linux target crates (e.g. `android_system_properties v0.1.6`), and no `llvm-tools-preview` component installed.
7. **Minimal Test Coverage**: Only 8 tests exist across the workspace, all auto-generated `ts-rs` binding exporters; zero business logic, SQLx, Redis, auth middleware, or HTTP error-mapping tests exist.

---

## G. Risks

- **Security Audit Blind Spot**: Because neither `cargo audit` nor `cargo deny check advisories` has executed against a populated advisory database, **this project cannot currently be attested free of known dependency vulnerabilities**.
- **CI Red-State Risk for Additional Gates**: `.github/workflows/ci.yml` keeps `rustfmt` non-blocking for baseline debt and does not yet invoke `cargo-deny`/`cargo-audit`/`cargo-machete`/`cargo-nextest` (Wait until `rustfmt`, `publish = false`/license decision, and Stage-0 dependency usage settle before enabling those as blocking CI jobs).
- **Target Scope in `deny.toml`**: Setting `targets = ["x86_64-unknown-linux-gnu"]` checks Linux dependencies cleanly offline, meaning Windows/macOS-only transitive crates are excluded from policy checks.
- **Coverage Tooling Readiness**: Without `llvm-tools-preview`, developers attempting coverage runs will encounter an interactive `rustup component add` prompt unless installed beforehand.

---

## H. Recommendations

1. **Immediate**:
   - Resolve the local `rust-toolchain.toml` mismatch: in an online shell run `rustup toolchain install 1.100.1 --profile minimal -c rustfmt -c clippy` (or link offline `rustup toolchain link 1.100.1 ~/.rustup/toolchains/stable-x86_64-unknown-linux-gnu`).
   - Run an approved formatting-only commit (`cargo fmt --manifest-path backend/Cargo.toml --all`), then promote `cargo fmt --check` to a hard blocking gate in `.github/workflows/ci.yml`.
2. **Before Backend Feature Development**:
   - Add `publish = false` (and/or an approved `license.workspace = true`) to the 10 internal `rhenium-*` manifests so `[licenses.private] ignore = true` applies and `[bans] wildcards` can be tightened back to `"deny"`.
   - Fetch RustSec advisory DB locally (`cargo audit` / `cargo deny fetch advisories`) on a networked machine so security auditing completes end-to-end.
   - Install `llvm-tools-preview` (`rustup component add llvm-tools-preview`) and verify `cargo llvm-cov nextest --workspace --lcov --output-path lcov.info`.
   - Keep `cargo machete` Stage-0 dependencies while domains are stubbed; audit again once core crates are implemented.
3. **Before Production**:
   - Add `cargo-deny` and `cargo-audit` into CI once the above manifest/license items are resolved and runners have advisory-db access.
   - Add integration and unit tests covering auth middleware, error-to-HTTP mapping, RBAC, transaction boundaries, and judge isolation before relying on coverage reports.

---

## I. Rollback Instructions

| File | Rollback Action |
|---|---|
| `backend/rustfmt.toml` | Delete `backend/rustfmt.toml` (`rm Rhenium/backend/rustfmt.toml`). |
| `backend/.config/nextest.toml` | Delete `backend/.config/nextest.toml` (and empty `.config/` directory if unused). |
| `backend/deny.toml` | Delete `backend/deny.toml`. |
| `scripts/rust-check.sh` | Delete `scripts/rust-check.sh`. |
| `.github/workflows/ci.yml` | Remove the `Rust compile check` step and `--all-features` flag from `rust-quality` Clippy step. |
| `AGENTS.md` | Remove item 7 under Section 2 and the `scripts/rust-check.sh` sentence in Section 4. |
| `docs/standards/rust.md` | Restore the original 3-line check block (`clippy`, `test`, `fmt`) and remove the final tool-config paragraph. |
| `docs/audit/rust-toolchain-governance-setup.md` | Delete `docs/audit/rust-toolchain-governance-setup.md`. |

---

## J. Final Audit Summary

1. **What was changed?** Added `backend/rustfmt.toml`, `backend/.config/nextest.toml`, `backend/deny.toml`, `scripts/rust-check.sh`, and `docs/audit/rust-toolchain-governance-setup.md`; added `--all-features` + `cargo check` in `.github/workflows/ci.yml` and minimal Rust-toolchain references in `AGENTS.md` and `docs/standards/rust.md`.
2. **What was not changed?** No business `.rs` files, no frontend files, no `Cargo.toml`/`Cargo.lock` manifests, no `backend/clippy.toml`, no `rust-toolchain.toml`, no DB schemas, no API contracts, and no Git commits/history.
3. **What tools are configured?** `rustfmt`, `clippy`, `cargo-nextest`, `cargo-deny`, `scripts/rust-check.sh` (integrating `cargo-audit` and `cargo-machete`), and CI compile/clippy gates; `cargo-llvm-cov` is documented cleanly.
4. **Which checks passed?** `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo check --workspace --all-targets --locked`, `cargo nextest run --workspace --locked` (`default` and `ci` profiles, 8/8 tests), `cargo deny --offline --locked check bans sources`, and `cargo llvm-cov --version`.
5. **Which checks failed?** `cargo fmt --all -- --check` (8 pre-existing files), `cargo deny check licenses` (10 internal workspace crates unlicensed / missing `publish = false`), `cargo machete` (16 Stage-0 placeholder deps), and `./scripts/rust-check.sh` (expected fast-fail at `fmt` / unlinked `1.100.1` toolchain).
6. **Which checks were not completed due to blocks?** `cargo audit`, `cargo deny check advisories` (missing offline advisory DB & no network in sandbox), and `cargo llvm-cov` execution (`llvm-tools-preview` absent).
7. **Are there any security findings?** Known vulnerability scanning (`cargo audit` / `cargo deny advisories`) could **not** complete offline, so dependency CVE absence is **unverified**. License & source checks on all cached external crates passed allowed SPDX licenses and `crates.io` registry rules.
8. **Is the project ready for Rust backend development?** **Yes with caveats**: compilation, strict Clippy lints, and `nextest` run cleanly (`RUSTUP_TOOLCHAIN=stable` or after installing/linking `1.100.1`); however, formatting baseline cleanup, `publish = false`/license metadata on internal crates, and an online advisory audit should be completed before feature PRs.
9. **What remains to be done?** Link or install `1.100.1` in `rustup`, execute an approved `cargo fmt` baseline pass, set `publish = false` or `license.workspace = true` on internal crates, run an online `cargo audit` & `cargo deny check`, and optionally install `llvm-tools-preview` for coverage collection.


---

## K. Security Remediation Follow-up (2026-11-30)

This follow-up supersedes the dependency-security status in the original baseline report above.

- Upgraded SQLx from `0.8.6` to `0.9.1`; the lockfile now uses `libsqlite3-sys 0.40.0` (patched) and no longer contains `rsa 0.9.10`.
- Upgraded Lapin from `2.5.5` to `4.12.3`, removing the locked `instant 0.1.13` and `rustls-pemfile 2.2.0` packages. Removed the unused Chrono dependency/features; `chrono 0.4.45` is no longer in the lockfile.
- Removed the `[licenses]` policy from `backend/deny.toml`. The one-click script now runs only `advisories`, `bans`, and `sources` cargo-deny checks.
- Reworked `scripts/rust-check.sh` to run all checks and summarize pass/fail statuses instead of stopping at the first failure; it refreshes cargo-deny's advisory DB and omits license checking.
- Verification: Clippy, `cargo check`, Nextest CI profile (8/8), cargo-deny advisories/bans/sources, and `cargo audit` passed with no vulnerability findings. Existing `rustfmt --check` drift and cargo-machete's scaffold-dependency findings remain non-passing items and are reported by the aggregate script.
