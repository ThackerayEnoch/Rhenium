# Tasks

## 1. Migration

- [x] 1.1 Restore administration navigation, register the six routes and verify the top bar and sidebar against the old shell.
- [x] 1.2 Migrate the problem list, filters, paging and confirmed visibility updates.
- [x] 1.3 Migrate the shared create/edit form, images, tags, languages, safe preview and checker compilation.
- [x] 1.4 Migrate testcase CRUD, previews, attachments, pair/ZIP upload and partial deletion recovery.
- [x] 1.5 Migrate tag management and its keyboard and confirmation flows.
- [x] 1.6 Migrate all four rejudge scopes and the dispatch result display.

## 2. Acceptance

- [x] 2.1 Compare mounted sources against the migrated pages at desktop, old breakpoint edges and phone widths. Preserve paired screenshots, measure the affected regions and exercise keyboard, routing and permissions. Record approved deviations and unverified areas.
- [x] 2.2 Run frontend `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build` and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`. Run root `make check`, `make fmt-check`, `make openspec-validate`, `make openspec-archived` and `git diff --check`. `make check` verifies contracts without rewriting. Existing legacy Sass import deprecation notices are expected. Report live-system and unexercised scenarios explicitly.
