# Tasks

## 1. Administration routes and access

- [x] 1.1 Add `AdminDashboard` and `AdminNotices` PageIds, Rhenium routes, permission mappings, menu entries, and breadcrumbs; add route/access tests and verify with `pnpm test` from `frontend/`.
- [x] 1.2 Preserve the approved V08D menu scope by adding only dashboard and notice entries; verify system configuration remains absent and the notice page preserves its legacy non-highlighted menu state.

## 2. Monitoring and audit feature

- [x] 2.1 Add typed feature operations for monitor overview, system health, error summaries/details, and operation logs using generated contracts; cover query mapping, cursors, and independent error states with `pnpm test` from `frontend/`.
- [x] 2.2 Migrate the mounted `DashboardView.vue` structure to the classic dashboard, bind only contract-backed values, keep unsupported legacy metric positions empty, and preserve the read-only error-detail interaction; record source, mappings, missing fields, and screenshots in `frontend/docs/v08d.md` and verify with `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` from `frontend/`.

## 3. Notice-management feature

- [x] 3.1 Add typed notice list/create/update/delete operations with server pagination and permission-aware actions; cover field mapping, pagination, metadata preservation, and rejected writes with `pnpm test` from `frontend/`.
- [x] 3.2 Migrate the mounted `NoticeList.vue` DataTable and Dialog structure, retain the legacy column order and empty last-updater cells, and document source, wiring, screenshots, and approved adaptation in `frontend/docs/v08d.md`; verify read/manage role behavior and CRUD outcomes with `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` from `frontend/`.

## 4. Browser and repository verification

- [x] 4.1 Compare old/new Chrome dashboard and notice views with equivalent role, data, theme, and viewport at desktop, legacy responsive breakpoint edges, and phone width; retain screenshots and record measured differences and unverified items in `frontend/docs/v08d.md`.
- [x] 4.2 Run `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`, and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` from `frontend/`; run `make check`, `make fmt-check`, `make openspec-validate`, `make openspec-archived`, and `git diff --check` from the repository root; record exact results and verify generated contracts remain unchanged.
