# Frontend Standards

- Node is pinned in CI; pnpm is activated at the exact version declared by the root and frontend package manifests. Install with `pnpm install --frozen-lockfile` in `frontend/`.
- Use Vite+ commands (`vp check`, `vp test --run`, `vp build`, `vp fmt`) as exposed by the frontend scripts. Do not add parallel ESLint/Prettier configuration without an explicit decision.
- HTTP calls use `openapi-fetch` with `frontend/src/api/generated/schema.d.ts`. Do not hand-maintain duplicate HTTP request/response types or use `any` to bypass contract errors.
- `schema.d.ts` is generated from OpenAPI and must not be edited manually. Run `make sync-contracts` only when intentionally updating generated contracts; ordinary validation uses `make verify-contracts` and must not rewrite the worktree.
- Handle authentication, user-provided content, file names, and rendered markdown as untrusted input.
