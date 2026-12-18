# Design

## Context

The V06 plan and the observable adjustments below received human approval in chat. The legacy contest routes are mounted by `src/homework/routes/homework.ts`. V05 already provides typed submission, status, and draft state.

## Goals / Non-Goals

- Restore the actual contest templates, CSS, SVGs, slots, and responsive interactions in classic.
- Keep one Rhenium router and the generated API client. Reuse submission and Markdown behavior. Contest administration remains V08.

## Decisions

| Legacy source | Classic integration |
| --- | --- |
| `src/common/views/layout/AppTopBar.vue:45–50` | Restore the original competition link and icon in the next reserved MegaMenu slot, after judging. Use `/contests` and highlight contest views. Standalone contest problem detail highlights the legacy problem menu item. |
| `src/homework/views/homeworkIndex.vue` | Restore Select, InputGroup, DataTable, columns and pagination. Use A59 with keyword and joined filter. Missing title-independent fields keep their original cells with empty values. |
| `homeworkDetail.vue`, `IntroComponent.vue`, `JoinHomeworkComponent.vue` | Restore header, time progress, tabs, sidebar, panels and join view. Use A60 and A65 with existing safe login return. Keep fields without overview values in place. Staff may use pre-start tabs when the service returns `can_manage`. |
| `ProblemsComponent.vue` and `src/problem/views/ProblemDetail.vue` | Bind A66 and A67. Display the legacy sequence letter, AC and 已提交 badges. Use effective contest limits and languages. Display the stack limit after time and memory. Keep the old fixed sidebar and paired samples at narrow widths. Retain the provider row with an empty value and bind the original AC row to real participant progress. Reuse V05 editor, draft, submit and result state with contest scope. |
| `src/problem/views/StatusIndex.vue` and `StatusDetail.vue` | Reuse V05 presentation and judging data. Source the list contest ID from its route and retain record detail authority at A78/A79. |
| `RankingComponent.vue` | Keep original grid, colors, pagination and locate-me. Bind A68 in server order. Username column displays user ID and the name column is blank. Remove export controls and the old countdown. Keep refresh. |
| `NotificationComponent.vue` | Keep the announcement display and safe preview using A61. Resolve public author nicknames through the existing profile read and keep missing values blank. Administrative publishing remains V08. |
| `ClarificationsComponent.vue` | Place thread list in the contest outlet. Reuse the original full-screen chat as thread detail, using real thread IDs. New thread composition adds a required title and optional problem above the legacy Markdown input. Remove the image tool. |

- Put typed A59–A68 clients and query/mutation state in `features/contests/`. Persist route filters in the query where appropriate. Separate all polling and pending state by account, contest, and resource. Guard stale results when route or identity changes.
- Render contest content through safe Markdown. Keep the join password in the join form, clear it on success/exit, and keep it out of URLs, logs, and persistence.
- Treat API errors and server flags as the access boundary. No pre-start or hidden contest data is inferred. Use literal server `display_seq` including zero. Use existing pagination and field-level result gates.

## Risks / Trade-offs

The old responses carried labels and statistics that the current endpoints omit. Only approved empty cells and substitutions are used. Legacy clarification views originally showed a single conversation. The approved thread list and composer fields bridge the current contract. Any newly found visual or interaction change requires approval for the affected region while unrelated work proceeds.
