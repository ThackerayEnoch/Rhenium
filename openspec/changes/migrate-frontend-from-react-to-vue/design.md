# Design: React-to-Vue frontend replacement

## Decisions

- Replace the existing `frontend/` application in place; do not keep parallel React and Vue apps.
- Vue 3 + TypeScript is the target UI framework. PrimeVue is the selected primary component library.
- Keep Rhenium's current frontend root path (`/`) and current Rhenium routes. Do not add old-system URL compatibility.
- Keep pnpm and Vite+ as the baseline toolchain unless V00 verifies that a required Vue plugin or command is incompatible. Remove React-only packages and integrations rather than leaving unused compatibility layers.
- Use Rhenium's generated OpenAPI schema and existing API client boundary. The legacy Vue API modules, endpoint names, DTOs, and client-side permission checks are reference evidence only, not implementation contracts.
- Deliver only the `classic` theme. Directly migrate the old mounted Vue views, components, styles and assets. Preserve the old responsive behavior, along with DOM, slots, classes, dimensions, fonts and interaction. Any visual or interaction trade-off is listed by location and confirmed with the user before changing the affected area.

## V00 discovery baseline

Original framework-migration baseline:

- `frontend/` is React 19 + TypeScript + Vite+, with React Router, TanStack Query, Tailwind CSS, Base UI/shadcn, `openapi-fetch`, Vitest and Playwright.
- Existing docs contain a B00 migration matrix, route map, API coverage, classic visual baseline, and acceptance checklist, but they were written for the React implementation plan and need a Vue-specific audit.
- Existing React B01/B02 work is present and must be treated as behavior and workflow evidence to revalidate, not as Vue implementation to preserve.
- The old source tree is available read-only at `/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Distributed-OnlineJudge-Vue-main` in this environment. Documentation should refer to it as an external reference checkout, not assume it is committed in this repository.
- The old source has route families for home/notices, auth, problems/submissions, profile, homework/contests, issues, messaging, and administration; several are obsolete, unsupported, or have no direct one-to-one Rhenium equivalent.

V00 reconciled the existing matrix against the checked-out source and current backend/OpenAPI evidence. It confirmed 71 path declarations/62 unique legacy paths, 58 target PageIds, and complete 110-operation OpenAPI coverage. User-confirmed scope: no legacy account/password/SSO migration; FPS whole-problem import excluded; only classic is delivered, with no second theme or account preference synchronization in this change. The absolute local source path is environment-specific; stable source-relative paths are used in the matrix.

The refreshed V00 starts from the existing Vue registry with 12 routes. [V00 findings](../../../frontend/docs/v00-findings.md) record mounted views, shell dependencies, data and event connections, and pending exceptions including the later-batch menu items, legacy brand/version, messages and palette. Registration and global ranking have no mounted legacy equivalent. The legacy profile route combines public and self-editing views, while current Rhenium keeps separate URLs.

## Proposed implementation seams

- `app/`: Vue application bootstrap, one router, global providers/error handling, and route-level access gates.
- `api/`: existing generated OpenAPI contract, typed request client, and normalized error handling; no copied DTOs.
- `features/`: business queries/actions/state organized by Rhenium domains, independent of presentation.
- `theme/` and `themes/classic/`: keep a lightweight page identifier/view boundary and implement classic layouts/views. Do not introduce a theme-preference store or switching loader without an approved consumer. Views consume feature interfaces and do not redefine API or authorization rules.
- Shared state that must survive route/view transitions stays outside disposable page components. If theme switching is proposed later, separately specify loading fallback and preservation of drafts, focus, selection, and reading anchors.

Preserve the existing Vite+ and PrimeVue bootstrap. Verify the locked component/preset versions against legacy rendering. Import the legacy global SCSS, Tailwind entry and icon styles in their original order. Use the existing route registry and view outlet for the legacy main and auth shells. Vue state needed only to render a view stays in classic. Use the existing feature/session state for loading, retry, submission and permission-dependent controls.

## Migration and compatibility

- Root path is `/`; no legacy `/app` or old-system path redirects are required.
- Preserve current Rhenium-supported URL behavior where it exists. Any change to a current Rhenium URL must be called out for explicit review.
- Migrate old view files into classic, then map their data and events to Rhenium features. Adopt old presentation dependencies only where consumed.
- Legacy features without a current Rhenium contract are either explicitly excluded or listed in an API gap with evidence and an owner/closure criterion.

## Risks and mitigations

- **Behavior loss in framework replacement:** capture old-to-new workflow matrix and current React behavior before removing React; test each migrated flow.
- **Legacy API assumptions leaking in:** only generated Rhenium contracts and mounted handlers are authoritative; matrix records evidence and caveats.
- **Dependency/tooling incompatibility:** prove Vue + PrimeVue works with locked pnpm/Vite+ in the first implementation batch before bulk migration; update lockfiles only with the approved package manager.
- **Scope creep across backend:** separate any required API/spec/DB changes into reviewed cross-layer OpenSpec changes before implementing those behaviors.
- **Outdated documentation:** mark React completion records as historical and update canonical instructions before V01 begins.

## Verification strategy

For V00, validate source/target inventory, document links and the current contract boundary. For implementation, pass the shell comparison before changing individual pages. Capture both renders at matching viewport sizes, including both sides of the applicable original breakpoints, theme and role. Compare geometry, DOM/component boundaries, route selection, opening and closing, focus and keyboard actions. Record differences and user decisions per page, and mark missing browser evidence as unverified. Run the commands in `tasks.md`.

## V02 authentication workflow review

V02's previously approved auth flow and review are recorded in `frontend/docs/v02-review.md`. The restored UI uses the existing OpenAPI and lifecycle/session implementation, including first and normal password change, server policy, safe return targets and session failure handling. Profile and avatar editing remain V03.


## V03 scope approval

The V03 pages and field-by-field mapping are proposed in `frontend/docs/v03-review.md`. V03 includes personal profile updates, permission-gated nickname editing, and image upload in addition to public portal/profile/ranking. The user approved the plan on 2026-12-17, including Markdown display with raw HTML disabled and sanitized, and a blank welcome-image region when no suitable asset exists. Implement the reviewed privacy, authorization, and file-handling boundaries only; pause if actual API behavior conflicts with the contract.

## V04 scope approval

The V04 problem catalog/detail plan is recorded in `frontend/docs/v04-review.md`. The user approved preserving the legacy two-column layout and field ordering without a new layout, pruning unsupported personal verdicts/author/submission actions, selecting random problems only from real API-returned IDs, and allowing a safe math-display implementation. V04 uses only public problem/detail/tag contracts; code editing and submission remain V05.


## V04 closeout review

The user accepted the Chinese document language and its measured font-width differences. Preserve keyboard tag filtering and copy feedback, and update the sidebar on problem-link focus. Restore the legacy transient topic-access warning for three seconds.

Directly migrate the legacy generic 403 and 404 templates and scoped styles. Keep the 403 in the portal shell and the 404 at the standalone outlet. Use Rhenium in each footer and omit the unverified log claim. Let the 403 return to a prior in-app entry or to the root on direct entry. The 404 returns to the root. Both actions are keyboard-accessible. Preserve Rhenium's sanitized application error and loading fallbacks.
