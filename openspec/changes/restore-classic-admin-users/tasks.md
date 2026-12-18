# Tasks

## 1. Administration shell and account views

- [x] 1.1 Migrate the shell, sidebar, breadcrumb and management entry. Register route access and compare equivalent legacy/current navigation before proceeding to page acceptance.
- [x] 1.2 Migrate the user listing and account operations, including explicit password reset and multi-role selection.
- [x] 1.3 Migrate spreadsheet import and account generation with local preview and transient generated passwords.
- [x] 1.4 Migrate per-user IP strategies, batch preview/import, online sessions and cursor-paginated login logs.
- [x] 1.5 Migrate role permission bindings, members and the read-only permission catalog.

## 2. Acceptance

- [x] 2.1 Compare each migrated view and its legacy source at the applicable breakpoints, desktop and mobile. Record approved differences and verify role, keyboard, confirmation, errors, export and stale-session behavior.
- [x] 2.2 Run frontend `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`, `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`, and root `make check`, `make fmt-check`, `make openspec-validate`, `make openspec-archived`, `git diff --check`. Verify generated contracts without writing. Treat live deployment, protected data and unexercised roles as unverified.
