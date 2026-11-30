---
name: rhenium-quality-gates
description: Run Rhenium repository checks safely, distinguish blocking gates from known debt, and verify generated contracts without rewriting the worktree.
---

# Rhenium Quality Gates

1. Read `AGENTS.md` and inspect `git status --short --branch`; preserve existing changes.
2. Confirm Rust commands run against `backend/Cargo.toml`.
3. Run `make check` for Clippy, Rust tests, non-writing contract verification, frontend checks, and frontend tests.
4. Run `make build` only when a build is needed.
5. Run `make fmt-check` separately. Until the approved formatting-only baseline cleanup, report its failure as known debt; do not claim it passed and do not format files without approval.
6. Run `openspec validate --all --strict` and `openspec validate --archived`.
7. Report each command, exit status, environment/tool versions, and any tests not present. Do not call generated binding tests business-logic coverage.
8. Never run a check that silently rewrites generated artifacts; use `make sync-contracts` only when the task explicitly intends a contract update.
