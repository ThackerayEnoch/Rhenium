# Tasks

## 1. Administration navigation and contest list

- [x] 1.1 Register contest PageIds, Rhenium admin routes, ownership-aware menu entries, and breadcrumbs; add route/access tests and verify with `pnpm test` from `frontend/`.
- [x] 1.2 Migrate the legacy contest list with API-backed scope, search, paging, creator ID, Rhenium links, and confirmed visibility updates; cover success and rejected-update recovery with `pnpm test` and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` from `frontend/`. Batch 2 supersedes the creator ID display in `openspec/specs/contest-lifecycle-and-access/spec.md`.
- [x] 1.3 Record the mounted list/shell sources, feature wiring, approved layout exceptions, and comparison evidence in `frontend/docs/v08c.md` as list work is completed.

## 2. Contest creation, editing, and roster operations

- [x] 2.1 Migrate create/edit fields, lineup/language choices, safe Markdown, image uploads, and copy-from-contest behavior through generated contracts; verify form behavior and validation with `pnpm test` from `frontend/`.
- [x] 2.2 Implement resolved-user participant selection and separate collaborator/participant writes with partial-failure recovery; cover unmatched identifiers, creator/global manager, collaborator-only participant access, and denied core updates with `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` from `frontend/`.
- [x] 2.3 Record old source positions, route/API wiring, permission boundaries, and the approved missing-class adaptation in `frontend/docs/v08c.md`.

## 3. Contest statistics

- [x] 3.1 Add the Chart.js runtime dependency required by PrimeVue Chart, migrate the legacy statistics view using real aggregate and per-problem response fields, leave unsupported chart/table regions blank, and verify values/empty regions with `pnpm test` and `pnpm build` from `frontend/`. Batch 2 supersedes the blank trend and student placeholders in `openspec/specs/contest-rank-and-clarifications/spec.md`.
- [x] 3.2 Record the source-to-feature wiring and contract-backed versus unavailable fields in `frontend/docs/v08c.md`.

## 4. Visual and integration acceptance

- [x] 4.1 Compare old/new Chrome pages with equivalent theme, role, data, and viewports at desktop, legacy breakpoint edges, and phone width; retain screenshots and document any measured differences in `frontend/docs/v08c.md`.
- [x] 4.2 Run `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`, and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` from `frontend/`; run `make check`, `make fmt-check`, `make openspec-validate`, `make openspec-archived`, and `git diff --check` from the repository root; record results and unverified live-system behavior.
