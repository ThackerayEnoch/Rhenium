# Design: React-to-Vue frontend replacement

## Decisions

- Replace the existing `frontend/` application in place; do not keep parallel React and Vue apps.
- Vue 3 + TypeScript is the target UI framework. PrimeVue is the selected primary component library.
- Keep Rhenium's current frontend root path (`/`) and current Rhenium routes. Do not add old-system URL compatibility.
- Keep pnpm and Vite+ as the baseline toolchain unless V00 verifies that a required Vue plugin or command is incompatible. Remove React-only packages and integrations rather than leaving unused compatibility layers.
- Use Rhenium's generated OpenAPI schema and existing API client boundary. The legacy Vue API modules, endpoint names, DTOs, and client-side permission checks are reference evidence only, not implementation contracts.
- Deliver only the `classic` theme in this migration. Reproduce the legacy page layout and data ordering 1:1, allowing narrow screens to collapse regions while preserving information order. Preserve clean module boundaries for possible future themes, but do not implement a second theme, theme switching/preview, or account theme-preference sync/API in this scope.

## V00 discovery baseline

Observed in the current workspace:

- `frontend/` is React 19 + TypeScript + Vite+, with React Router, TanStack Query, Tailwind CSS, Base UI/shadcn, `openapi-fetch`, Vitest and Playwright.
- Existing docs contain a B00 migration matrix, route map, API coverage, classic visual baseline, and acceptance checklist, but they were written for the React implementation plan and need a Vue-specific audit.
- Existing React B01/B02 work is present and must be treated as behavior and workflow evidence to revalidate, not as Vue implementation to preserve.
- The old source tree is available read-only at `/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Distributed-OnlineJudge-Vue-main` in this environment. Documentation should refer to it as an external reference checkout, not assume it is committed in this repository.
- The old source has route families for home/notices, auth, problems/submissions, profile, homework/contests, issues, messaging, and administration; several are obsolete, unsupported, or have no direct one-to-one Rhenium equivalent.

V00 reconciled the existing matrix against the checked-out source and current backend/OpenAPI evidence. It confirmed 71 path declarations/62 unique legacy paths, 58 target PageIds, and complete 110-operation OpenAPI coverage. User-confirmed scope: no legacy account/password/SSO migration; FPS whole-problem import excluded; only classic is delivered, with no second theme or account preference synchronization in this change. The absolute local source path is environment-specific; stable source-relative paths are used in the matrix.

## Proposed implementation seams

- `app/`: Vue application bootstrap, one router, global providers/error handling, and route-level access gates.
- `api/`: existing generated OpenAPI contract, typed request client, and normalized error handling; no copied DTOs.
- `features/`: business queries/actions/state organized by Rhenium domains, independent of presentation.
- `theme/` and `themes/classic/`: keep a lightweight page identifier/view boundary and implement classic layouts/views. Do not introduce a theme-preference store or switching loader without an approved consumer. Views consume feature interfaces and do not redefine API or authorization rules.
- Shared state that must survive route/view transitions stays outside disposable page components. If theme switching is proposed later, separately specify loading fallback and preservation of drafts, focus, selection, and reading anchors.

Exact state/query libraries and component styling approach will be finalized in V01 based on existing code and compatibility checks; PrimeVue itself is decided.

## Migration and compatibility

- Root path is `/`; no legacy `/app` or old-system path redirects are required.
- Preserve current Rhenium-supported URL behavior where it exists. Any change to a current Rhenium URL must be called out for explicit review.
- Migrate by business workflow, not by copying the old directory structure wholesale.
- Legacy features without a current Rhenium contract are either explicitly excluded or listed in an API gap with evidence and an owner/closure criterion.

## Risks and mitigations

- **Behavior loss in framework replacement:** capture old-to-new workflow matrix and current React behavior before removing React; test each migrated flow.
- **Legacy API assumptions leaking in:** only generated Rhenium contracts and mounted handlers are authoritative; matrix records evidence and caveats.
- **Dependency/tooling incompatibility:** prove Vue + PrimeVue works with locked pnpm/Vite+ in the first implementation batch before bulk migration; update lockfiles only with the approved package manager.
- **Scope creep across backend:** separate any required API/spec/DB changes into reviewed cross-layer OpenSpec changes before implementing those behaviors.
- **Outdated documentation:** mark React completion records as historical and update canonical instructions before V01 begins.

## Verification strategy

For V00, validate inventory/document links and verify every retained capability against its handler, router assembly, OpenAPI operation, and relevant spec. For implementation batches, run the repository's frontend check, type check, unit tests, build, contract verification, and focused browser acceptance; report baseline debt separately. Exact commands are listed in `tasks.md` and frontend acceptance documentation.

## V02 authentication workflow review (pending user approval)

V02's detailed implementation boundary, contract mapping, state model, security risks, legacy-source comparison, and acceptance matrix are recorded in `frontend/docs/v02-review.md`. Authentication is security-sensitive: do not implement this batch until the user explicitly reviews and approves that plan. The UI consumes only the existing OpenAPI and lifecycle/session specifications; it must not modify API, database, cookie, or authorization behavior. If implementation evidence conflicts with those sources or requires a new contract, stop and propose a separately reviewed change. The account portion in V02 is limited to current identity summary and security-flow entry points; profile/avatar editing remains V03.


## Legacy layout fidelity (user decision)

The user explicitly directed that page layouts and data arrangement match the legacy Distributed OnlineJudge Vue site 100%. Treat its page regions, ordering, field/table order, alignment, and relative sizing as the visual baseline; do not independently redesign. Responsive breakpoints may collapse regions only while preserving the original information order. Continue to use Rhenium OpenAPI, server authorization, current behavior specifications, and actual returned data as the sole behavioral/data contract; never reproduce unsupported legacy APIs, mock values, or privacy leaks. V02 authentication pages were adjusted to this baseline in commit `6159fe9`.

## V03 scope approval

The V03 pages and field-by-field mapping are proposed in `frontend/docs/v03-review.md`. V03 includes personal profile updates, permission-gated nickname editing, and image upload in addition to public portal/profile/ranking. The user approved the plan on 2026-12-17, including Markdown display with raw HTML disabled and sanitized, and a blank welcome-image region when no suitable asset exists. Implement the reviewed privacy, authorization, and file-handling boundaries only; pause if actual API behavior conflicts with the contract.

## V04 scope approval

The V04 problem catalog/detail plan is recorded in `frontend/docs/v04-review.md`. The user approved preserving the legacy two-column layout and field ordering without a new layout, pruning unsupported personal verdicts/author/submission actions, selecting random problems only from real API-returned IDs, and allowing a safe math-display implementation. V04 uses only public problem/detail/tag contracts; code editing and submission remain V05.
