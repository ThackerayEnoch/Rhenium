# Design

## Context

See `proposal.md` for motivation and `specs/` for the observable page behavior. V08A supplies the admin shell and V08B/V08C establish the PageId, route, permission, feature, and classic-view patterns. The mounted legacy sources are `src/admin/views/DashboardView.vue` and `src/admin/components/notice/NoticeList.vue`. Their API files target legacy endpoints. Rhenium already provides monitor and notice operations in the generated OpenAPI contract. The old `/admin/config` menu destination has no routed component and is deferred by approval.

## Goals / Non-Goals

**Goals:**

- Preserve the mounted legacy dashboard and notice view structures, PrimeVue components, styles, and responsive behavior while replacing legacy API bindings and routes.
- Keep monitor and notice requests, query state, pagination, error mapping, and permission-sensitive actions in `features/admin/`.
- Add only the two approved pages to the single router, PageId registry, admin menu, access map, and breadcrumb behavior.
- Render contract-backed monitoring data in the existing dashboard regions and leave unsupported legacy metric positions empty.

**Non-Goals:**

- Do not add a system-configuration page, route, or menu entry.
- Do not add monitor error resolution controls. The mounted dashboard only opens error details, so V08D keeps those views read-only.
- Do not add backend/API operations, modify generated contracts, or change service authorization.
- Do not migrate old dashboard charts or metrics that have no equivalent Rhenium fields.

## Decisions

### Dashboard uses one legacy page with Rhenium monitor data

Register `/admin/dashboard` as one `AdminDashboard` PageId. Keep the old dashboard's card/grid, table, Chart, Timeline, and error-detail Dialog structure. Use `monitor_overview` for aggregate counts, verdicts, languages, hourly activity, active contests, and the approved stuck-submission count row; use `monitor_system_health` for PostgreSQL, Redis, RabbitMQ, storage, judgers, and API health; use cursor-paginated error and operation-log operations for the corresponding existing regions. Keep unsupported old title, summary, chart, and service/queue values empty. Do not synthesize counts or series. Independent monitor query failures must be represented in their own regions and must not erase successful regions.

The dashboard route and all data reads require `monitor:view`. Keep error details read-only because the old page offers only a detail action. The API's `monitor:manage` resolution operations are not exposed in this migration.

### Monitor logs preserve legacy read interactions

Request recent error and operation-log rows from their cursor-based endpoints, and keep the legacy local table and scrollable timeline presentation. Do not add search, filter, resolve, or batch-action controls that are absent from the mounted dashboard. The dashboard's error detail Dialog remains read-only.

### Notice management preserves the original list and dialogs

Register `/admin/notices` as `AdminNotices`. Keep the old DataTable columns, paginator, create/edit Dialogs, and Markdown editor. Fetch server-paged notices with a page size of 10 and bind the returned author and UTC timestamps. Leave last-updater cells empty because `NoticeDto` has no updater field. Display the actual `updated_at` value, as approved, despite the legacy template's `data.update` binding. Create submits title/content and relies on the documented defaults for visibility and pinning. Edit submits title/content only so the service preserves existing visibility and pinning values. Destructive operations use the old notice page's existing controls and display the actual API outcome.

Route visibility requires `notice:view`; create, update, and delete controls require `notice:manage`. The API remains authoritative. Do not recreate the old client or its hand-written DTOs.

Keep the legacy non-highlighted notice-menu state even though Rhenium's route is `/admin/notices`. The old sidebar link targeted `/admin/notices`, while the mounted legacy page was `/admin/notices/list`, so the old exact-path highlight comparison did not select the link.

### Rhenium owns routes, permissions, and feature state

Add dashboard and notice PageIds and route records to the existing registries. Menu entries are filtered from the current session permissions, while the router guard provides the existing navigation boundary and server operations remain authoritative. Put generated-contract calls and page state in `features/admin/monitor*` and `features/admin/notices*`; classic components receive those states and operations without embedding HTTP requests or duplicate permission rules.

### System configuration remains deferred

The legacy `/admin/config` item is not mounted by `src/admin/routes/adminRoutes.ts` and has no `.vue` page to migrate. No route or menu item will be added. A future configuration UI requires separate review because it has no legacy view source.

## Risks / Trade-offs

- [Rhenium monitor fields do not match every legacy dashboard metric] → Bind only returned values and preserve the corresponding legacy positions as empty regions.
- [Monitor calls can fail independently] → Load each data region independently and report its error locally so healthy regions remain visible.
- [Notice API results include hidden and pinned notices] → Preserve all row fields in the view model and avoid overwriting visibility or pin state when editing title/content.
- [Notice and monitor endpoints use separate permissions] → Gate page visibility and mutation controls using exact current permission codes, and rely on server authorization for requests.
- [The old dashboard used mock fallback rows] → Remove fixture fallbacks from production rendering and use explicit loading, empty, and error states.

## Migration Plan

1. Add PageIds, route guards, access mappings, navigation entries, and breadcrumbs for the dashboard and notice manager.
2. Implement typed monitor and notice feature operations using generated contracts, then migrate the dashboard and notice presentation components.
3. Add focused feature tests and Playwright coverage for permissions, loading/partial errors, filtering and paging, notice CRUD, and preserved notice metadata.
4. Compare old/new Chrome views with equivalent fixtures at desktop, legacy breakpoint edges, and phone width. Retain screenshots and document unpopulated legacy regions and measured differences.
5. Run frontend checks, tests, build, applicable E2E, repository checks, OpenSpec validations, and a read-only contract verification.

Rollback consists of reverting the V08D frontend and documentation change. No backend or database rollback is required.
