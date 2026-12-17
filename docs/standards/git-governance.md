# Git Governance

- Follow the [workspace protections](../../AGENTS.md) before editing. Review scoped diffs including generated and untracked files. Commit only on explicit request.
- Classify work using the [OpenSpec workflow](openspec-workflow.md), including eligibility for `skip_specs: true`.
- Keep Rust and pnpm lockfiles intentional. Use `--locked` and `--frozen-lockfile` in CI. Pin Node, Rust, pnpm, and GitHub Actions; update action SHA pins deliberately and review their source.
- Use [non-writing verification](verification-commands.md) in CI. CI success and the presence of Dockerfiles do not establish deployment readiness. Apply the [release criteria](security-and-testing.md).
