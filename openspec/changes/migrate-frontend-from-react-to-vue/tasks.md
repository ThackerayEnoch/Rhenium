# Tasks

## 1. V00 refresh — Direct source migration plan

- [x] 1.1 Trace the old shell and each currently registered page to its mounted source or document where no equivalent exists. Verify the source, destination, binding, and exception inventory in `frontend/docs/v00-findings.md`.
- [x] 1.2 Reconcile the direct migration rule and acceptance sequence in the frontend guide, progress tracker, visual baseline, and this Change. Keep historical checks distinguishable from the current plan.
- [x] 1.3 Record the user's review of unsupported navigation items, brand and account menu in `frontend/docs/v00-findings.md`.
- [ ] 1.4 Resolve remaining page-level visual or interaction trade-offs before modifying the affected area. The V01 ranking link, session Toast, footer and keyboard decisions are recorded in `frontend/docs/v00-findings.md`.

## 2. V01–V04 classic restoration

- [x] 2.1 Restore `AppLayout.vue` and `AppTopBar.vue`, the separate auth shell, and their actual presentation dependencies. Confirm the three MegaMenu slots, stylesheet order, brand and menu geometry, and existing session events.
- [x] 2.2 Compare both running shells in the agreed roles and themes at desktop, mobile, and both sides of the old breakpoints. Retain paired screenshots and results for expansion, click-away, navigation, highlighting, and keyboard behavior before moving to individual pages.
- [x] 2.3 Restore the V02 auth pages. Verify login and safe redirects, registration policy, and both password flows with focused browser regression and per-page comparison. Record source-free pages and approved decisions.
- [ ] 2.4 Restore the V03 portal and V04 problem views. Verify existing fetch/retry, pagination, filters, profiles, rendering, and samples with focused regression and per-page comparison. Retain screenshots and record decisions for differences.
  - The V03 portal comparison is recorded in `frontend/docs/v03.md`. The V04 views, comparison, and pending visual and interaction decisions are recorded in `frontend/docs/v04.md`.
- [ ] 2.5 Restore the V01 status pages and compare their route behavior and presentation. Verify application loading and error fallback at the existing view outlet.
- [ ] 2.6 Run the frontend and read-only contract checks below, record actual command results and unsupported comparisons in `frontend/docs/acceptance.md`, and review the scoped diff. The V05+ work stays in its planned batches.

## Original V00 — Framework migration baseline (historical)

- [x] Inventory the old Vue source routes, route guards, nested views, menus, dialogs, bulk operations, APIs, assets, and role-sensitive workflows. Keep source read-only. (V00 findings document records the confirmed product boundaries.)
- [x] Reconcile `frontend/docs/migration-matrix.md`, `route-map.md`, and `api-coverage.md` with the checked-out legacy source and current Rhenium handlers, `build_router` assembly, OpenAPI contract, requirements baseline, and relevant OpenSpec specs.
- [x] Label each old capability as retained in a specific batch, adapted, excluded by product scope, or blocked by a verified API/authorization gap. Cite source-relative paths and Rhenium evidence; record user-confirmed exclusions: no old account migration and no FPS whole-problem import.
- [x] Revise the roadmap for Vue 3 + PrimeVue; preserve the agreed root URL policy and workflow-based sequencing. Mark React B01/B02 records as historical evidence, not current completion.
- [x] Update frontend standards, frontend README/docs index, progress, and OpenSpec project context to remove stale normative React assumptions and document Vue/PrimeVue constraints.
- [x] Record the Vue architecture, dependency/tooling verification questions, migration risks, and exact acceptance gates. Do not modify application code in V00.
- [x] Run documentation/link/inventory validation, `pnpm check`, `pnpm exec tsc --noEmit`, `make verify-contracts`, and `pnpm exec openspec validate --all --strict`; record results in `frontend/docs/acceptance.md`.
- [x] Present V00 findings and the revised batch plan for human review. User reviewed and resolved V00 scope on 2026-12-17; V01 is not started by this task.

## Original V01 — Vue foundation

- [x] Verify Vue 3 + PrimeVue integration with the pinned pnpm and Vite+ setup; record selected versions and styling/theme approach in `frontend/docs/v01.md`.
- [x] Replace React bootstrap/tooling with Vue bootstrap, routing, typed route/page registry, shared error/loading/empty states, and browser test foundation.
- [x] Keep typed `openapi-fetch` and generated schema; add Vue-appropriate tests without weakening TypeScript or contract checks.
- [x] Remove React-only runtime, plugins, components, tests, and dependencies after replacement coverage exists.
- [x] Verify `/`, V01 forbidden/404 route behavior, direct navigation, and responsive shell; add no old-system URL compatibility.

## Original V02 — Authentication, session, and account entry

- [x] Obtain explicit human approval of `frontend/docs/v02-review.md` before implementation (Level 3 authentication/security review gate; approved 2026-12-17).
- [x] Implement login, policy-gated registration, HttpOnly-cookie session restoration, logout, first-time password change, normal password change, and global identity summary using only existing generated contracts.
- [x] Implement guest/authenticated routing, safe same-origin return targets, loading/anonymous/authenticated/error states, and retry/race handling without storing raw tokens or treating network failures as logout.
- [x] Verify both password-change session outcomes, registration policy/error mapping, and all auth boundaries against `user-auth-lifecycle` and `auth-session`; stop on any contract/spec conflict.
- [x] Run focused unit/component/Playwright coverage and the V02 gates; document results and residual risks before user acceptance.

## Original V03 — Portal, notices, profiles, and ranking

- [x] Obtain explicit user approval of `frontend/docs/v03-review.md` before implementation; review public/private DTO separation, nickname permission, upload validation boundary, and safe notice rendering (approved 2026-12-17).
- [x] Reproduce legacy portal/notice/profile/ranking layout and data ordering 1:1, with responsive collapse preserving information order; map every displayed field to current Rhenium contracts.
- [x] Implement home announcements, notice list/detail, public profile, current-user profile editing/avatar upload, and ranking/pagination without mock fields or legacy APIs.
- [x] Verify loading/empty/not-found/error/retry, anonymous/private boundaries, nickname permission, upload outcomes, markdown/text safety, and responsive/keyboard layout.
- [x] Run focused tests and all V03 gates; document residual risks and await user acceptance before V04. User accepted V03 and approved V04 scope on 2026-12-17.

## V04+ — Business workflow migrations

- [x] V04: reproduce the legacy problem list/detail two-column layout and data ordering at `/problems` and `/problems/:problemId`.
- [x] V04: implement typed public problem/tag API consumers, URL-backed keyword/tag/page state, safe random navigation, detail states, sample copy, and sanitized problem content.
- [ ] V04: run focused browser checks, contract checks, and visual/keyboard review; document residual risks and obtain V04 acceptance.
- [ ] Migrate each subsequently approved workflow batch from the reviewed V00 roadmap, including normal, loading, empty, error, unauthenticated, and unauthorized cases as applicable.
- [ ] Validate data/actions/permissions against the same Rhenium contracts and current behavior, and follow the reviewed presentation plan for the batch.
- [ ] Close each batch with documented tests, visual/keyboard review, uncovered cases, and human approval before the next batch.

## Required checks

- V00 documentation checks: `pnpm check` (frontend), documentation link/inventory checks documented in `frontend/docs/acceptance.md`, `pnpm exec openspec validate --all --strict`, `pnpm exec openspec validate --archived` and `git diff --check`. The current frontend browser baseline has six stale-selector failures and a session retry click blocked by the fixed header. Recheck these on the restored views.
- Frontend batches: from `frontend/`, `pnpm check`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`, and `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` (focused by migration scope). From repository root, `make verify-contracts`.
- Final integration: run the repository's full checks as specified by `docs/standards/verification-commands.md`, including `make check`, and report environment limitations and known baseline debt.
