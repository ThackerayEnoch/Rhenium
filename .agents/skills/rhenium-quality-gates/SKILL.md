---
name: rhenium-quality-gates
description: Run Rhenium repository checks safely, distinguish blocking gates from known debt, and verify generated contracts without rewriting the worktree.
---

# Rhenium Quality Gates

1. Read the [engineering entry](../../../AGENTS.md) and [verification matrix](../../../docs/standards/verification-commands.md). Inspect `git status --short --branch` and preserve existing work.
2. For a full gate run `make check`, `make fmt-check`, `make openspec-validate` and `make openspec-archived` from the repository root. Record each separately. Formatting failure blocks the gate. Never silently repair it.
3. Apply the matrix's mandatory Rust dependency checks when triggered. Run builds only when needed. Check contracts without regeneration. A focused rerun is partial evidence, never a full pass.
4. Report commands, exit statuses, tool versions, missing or skipped tests and residual risk. Distinguish binding checks from business behavior. Inspect the final diff for unintended writes.
