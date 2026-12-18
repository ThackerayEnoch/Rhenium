## Context

The prior change restored the classic shell and problem views. The old application's `src/problem/routes/problemRoutes.ts` mounts `ProblemDetail.vue`, `StatusIndex.vue`, and `StatusDetail.vue`. Rhenium already implements A72 and A77–A79 with typed frontend bindings. The user reviewed the V05 scope and individual presentation and behavior choices in chat and explicitly approved recording and implementing this plan.

## Goals / Non-Goals

- Migrate the mounted templates and actual dependencies into classic. Keep the existing router, auth handling, API client, and backend authority.
- Cover practice submission and generic record browsing. Contest participation, remaining V04 acceptance items, and V06+ features stay in their respective changes.

## Decisions

| Legacy source | Target and integration |
| --- | --- |
| `AppLayout.vue`, `layout.ts`, layout SCSS, Tailwind, PrimeVue, and crest | Reuse migrated classic layout, styles, and assets. The app's existing outlet mounts the registered pages. |
| `AppTopBar.vue:39–44` | Restore the first reserved slot as the original judging item and icon in classic `layout/AppTopBar.vue`. List and detail use menu highlighting. |
| `ProblemDetail.vue:133–164,184–263` | Restore the practice actions and the two dialogs in the existing classic problem view or extracted direct template fragments. Keep editor, controls, and fixed and responsive widths. In the queue area display the returned number ahead including zero. A failed status read offers an inline retry. |
| `StatusIndex.vue:1–135,371–394` | Migrate the DataTable and scoped styles. Keep 30 rows and original control placement. Remove OI score and judge-source columns, use true IDs for problems and users, and resolve language names through the public catalog. The language cell links to detail on each returned record. The existing paginator area offers first, previous, next, and the real row range. |
| `StatusDetail.vue:1–165,437–453` | Migrate the status banner, table, diagnostic, 110px cases, and Prism okaidia code region. Omit OI score. Use existing public problem and user queries for detail labels with ID fallback. Existing denied card points to current list and preserves history back. |

- Register `/submissions` and `/submissions/:submissionId` in the current app registry. Use the existing safe redirect flow for both anonymous actions and consume the editor intent after login. Keep contest-specific actions out of practice views.
- Put queries, draft and submission state, duplicate suppression, and stale response handling in `features/submissions/`. Keep legacy presentation state in classic. Send typed `problem_id`, `language_id`, and original code to the API without a practice contest ID. Use the problem detail's available languages in the editor.
- Keep code, language, and editor history in memory by account and problem and clear on explicit logout or account change. Keep the user's work and the pending request across in-app navigation.
- Hold a cursor history per filter scope. Reset navigation on filter changes. Honor `has_more` and `next_cursor`. Reuse the refresh button to reload the current cursor. Links with no implemented applicable route remain plain IDs.
- Poll lightweight status for statuses 5, 6, and 7. Share overlapping reads by submission ID. Stop unused and terminal polling, guard against stale responses, and refresh detail on the terminal transition. Render code and diagnostics as text, using Prism on the authorized code element only. Gate each sensitive region using its own flag and value.

## Risks / Trade-offs

The list contract has no total count, arbitrary page access, title, nickname, per-record code visibility, OI score, or a field equivalent to the old judge source. These limitations explain the approved display changes. The status response's judge node is not the old source. Classic does not infer authorization from list cells or from a role. A timed-out POST may have reached the service, so the frontend preserves the draft and never auto-resends it. Record any additional observed visual or interaction difference and obtain approval before modifying its region.
