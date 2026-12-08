# Tasks

## 1. Config Externalization, Service Wiring & Option A Test Layout Remediation (Single Cohesive Batch)

- [x] 1.1 Add `toml` dependency to `backend/Cargo.toml` and `backend/crates/rhenium-infra/Cargo.toml` (updating `backend/Cargo.lock`), and verify `cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph all` and `cargo audit --file backend/Cargo.lock` pass cleanly with zero advisory exemptions.
- [x] 1.2 Implement per-service TOML + env override (`env > TOML > default`) config loading in `backend/crates/rhenium-infra/src/config.rs` (`ApiConfig`, `JudgerConfig`, `AuthConfig`/`SessionConfig`/`LoginGuardConfig`/`PasswordPolicyConfig`, `StorageConfig`, `GoJudgeConfig`) with `#[serde(default, deny_unknown_fields)]`, secret-key exclusion from TOML, and fail-fast validation; wire `max_image_bytes` into `StoragePaths` (with default wrapper preserved); split oversized inline tests in `rhenium-infra` (`config.rs`, `storage.rs`, `db.rs`, `cache/client.rs`) into sibling `*_tests.rs` files and verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-infra --locked`.
- [x] 1.3 Add `config/api.example.toml` and `config/judger.example.toml`, update `.env.example` and `docs/standards/rust.md` (Option A testing convention + three-tier config boundaries), and add black-box integration tests in `backend/crates/rhenium-infra/tests/config_loading.rs` verifying checked-in TOML templates, precedence, unknown-field/secret rejection, and API/Judger isolation (`cargo test --manifest-path backend/Cargo.toml -p rhenium-infra --test config_loading --locked`).
- [x] 1.4 Re-export `AuthConfig`, `SessionConfig`, `LoginGuardConfig`, and `PasswordPolicyConfig` from `rhenium-auth`; wire `SessionStore::with_config` (`token_ttl_secs`, `renew_threshold_secs`), `LoginGuard::with_config`, and `validate_strong_password_with_policy` (`min_len`, `max_len`), preserving existing default wrappers; split oversized inline tests in `rhenium-auth` (`middleware.rs`, `rbac.rs`, `session.rs`, `password.rs`) into sibling `*_tests.rs` files and verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-auth --locked`.
- [x] 1.5 Wire `ApiConfig::load_from_env` and externalized configs into `backend/apps/rhenium-api/src/main.rs` (`AppState` holding `SessionStore::with_config`, `LoginGuard::with_config`, `PasswordPolicyConfig`, `StoragePaths::with_max_image_bytes`) and `JudgerConfig::load_from_env` + `go_judge.http_timeout_secs` into `backend/apps/rhenium-judger/src/main.rs`; split `http.rs` inline tests into `backend/apps/rhenium-api/src/http_tests.rs` and verify with `cargo test --manifest-path backend/Cargo.toml -p rhenium-api -p rhenium-judger --locked`.
- [x] 1.6 Verify all Rust production files conform to Option A (`<= 150` lines for any remaining inline `#[cfg(test)] mod tests` block), total workspace test count exceeds the 140-test baseline, and run full repository verification from repo root:
  - `make fmt-check`
  - `make check`
  - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings`
  - `cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph all`
  - `cargo audit --file backend/Cargo.lock`
  - `make openspec-validate`
  Report unchanged known baseline debt honestly (`go-judge` `privileged: true` and dev `5050:5050` exposure, unauthenticated `rhenium-judger` `/internal/compile-*` placeholders, live Docker/PG/Redis runtime not executed offline, `JudgeTaskMessage` in OpenAPI schemas).

## Workflow follow-up

- Complete dual-axis `/code-review` (Standards + Spec) with `APPROVE` verdict.
- Sync delta specs and archive `externalize-config-and-test-layout` after explicit Owner approval.
- Run `make openspec-validate` and `make openspec-archived` after archiving.
