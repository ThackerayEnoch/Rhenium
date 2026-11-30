# Git Governance

- Before editing, inspect `git status --short --branch` and preserve all existing staged, unstaged, and untracked work. Never run `git reset`, `git clean`, broad checkout/restore, stash, or `git add -A` as a convenience.
- Keep changes scoped and review diffs, including generated files. Do not commit unless explicitly requested.
- Track behavioral changes through an OpenSpec Change; governance/tooling-only changes may use a documented `skip_specs: true` override when appropriate.
- Keep Rust and pnpm lockfiles intentional. Use `--locked` and `--frozen-lockfile` in CI. Pin Node, Rust, pnpm, and GitHub Actions; update action SHA pins deliberately and review their source.
- Generated contracts are read-only in ordinary checks. Use `make sync-contracts` only for intentional updates and inspect the exact generated diff; `make verify-contracts` is the non-writing CI check.
- CI is not production deployment evidence. The production Compose stack remains unverified while its referenced Dockerfiles are absent and judge isolation is unresolved.
