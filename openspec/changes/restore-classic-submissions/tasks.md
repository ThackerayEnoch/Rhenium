## 1. Source migration and wiring

- [x] 1.1 Restore the original judging item and register the two V05 pages. Verify desktop and mobile navigation, keys, focus, and highlights.
- [x] 1.2 Restore the problem actions, original code editor and result dialogs. Wire guest login return, account-scoped in-memory editor history, typed submit and status reads, pending/result states, and retry without duplicate submit.
- [x] 1.3 Directly migrate the old submission list and detail. Apply the approved cursor controls and metadata decisions, field-level gates, polling cleanup, scoped highlighting, and existing loading and error paths.

## 2. Verification and delivery

- [x] 2.1 Run scoped regression for login, draft and undo history, duplicate and indeterminate submit, cursor browsing, role and field visibility, and poll lifecycle. Capture paired Chrome screenshots for desktop, mobile, and both sides of legacy breakpoints and exercise click and keyboard flows.
- [x] 2.2 Run frontend `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`, and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`. Run root `make check` (includes read-only contract verification), `make fmt-check`, `make openspec-validate`, `make openspec-archived`, and `git diff --check`. V04 visual and generic-state acceptance remains open in its original change.
- [x] 2.3 Record V05 source paths, wiring, approved differences, screenshots and verification. Mark any real backend or role and viewport not verified. Obtain approval before changing a newly discovered visual or behavioral difference.
