## 1. Implementation

- [ ] 1.1 Restore the three rank download actions and join protected roster data by user ID. Verify permission handling, the three subsets and partial roster coverage.
- [ ] 1.2 Add the feedback exclusion query to the typed endpoint and apply it before paging and counting. Wire the default and explicit filters. Run `make sync-contracts` and inspect the generated deltas.
- [ ] 1.3 Reorganize the dashboard with Tailwind and PrimeVue and connect the read-only stuck-submission detail. Cover isolated errors, retry and monitor permissions.

## 2. Verification

- [ ] 2.1 Run `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build` and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` from `frontend/`. Test desktop and mobile dashboard layouts and all export/filter outcomes. Some classic fixtures still assume anonymous access before the global login wall.
- [ ] 2.2 Run `make check`, `make fmt-check`, `make openspec-validate`, `make openspec-archived` and `git diff --check` at the repository root.
