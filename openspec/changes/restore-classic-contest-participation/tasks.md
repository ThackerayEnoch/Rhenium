# Tasks

## 1. Contest navigation and core views

- [x] 1.1 Restore the competition MegaMenu item and route registry, and verify active state and desktop/mobile keyboard navigation.
- [x] 1.2 Migrate hall, contest shell, introduction, and join view with current server-side access outcomes, login return, paging, and filters.
- [x] 1.3 Migrate contest problem list, detail, submission action/status, and contest-scoped submission list. Reuse the authorized judging detail.

## 2. Scoreboard and communications

- [x] 2.1 Restore the scoreboard with server order, self-location, and refresh.
- [x] 2.2 Restore read-only announcements, clarification list, create form, and legacy chat detail with safe Markdown and server visibility.

## 3. Acceptance

- [x] 3.1 Verify roles, phase boundaries, access modes, contest/practice isolation, permissions, keyboard actions, refresh cleanup, and errors. Compare legacy and current browser screenshots at desktop, responsive breakpoint edges and mobile.
- [x] 3.2 Run frontend `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`, and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`. Run root `make check`, `make fmt-check`, `make openspec-validate`, `make openspec-archived`, and `git diff --check`.
- [x] 3.3 Record old source, migrated files, wiring, screenshots, approved differences, and verified/unverified scenarios. Keep V04 generic-state and visual signoff in the prior change.
