# Tasks

## 1. Restore feedback views

- [x] 1.1 Restore the old feedback menu item, editor dependencies, route registration and active state.
- [x] 1.2 Migrate the list, with real server filters, totals, signed-in scope and paging.
- [x] 1.3 Migrate creation and the shared issue form, safe Markdown preview and image staging with retry.
- [x] 1.4 Migrate detail, author labels, comments, editing, open and close, visibility and confirmed moderation deletes.

## 2. Verify

- [x] 2.1 Compare the old and new navigation first, then the three feedback views in matching browser environments. Record screenshots, source mappings, differences, keyboard and responsive checks, and unverified cases.
- [x] 2.2 Run frontend `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build` and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`. Run root `make check`, `make fmt-check`, `make openspec-validate`, `make openspec-archived` and `git diff --check`. Preserve the existing V04 acceptance debt in its own change.
