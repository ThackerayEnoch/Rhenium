## Context

The classic views already use typed Rhenium APIs. Legacy `RankingComponent.vue:33–41,624–672` separates exported rows by solved count. The current rank includes registered users with zero solves and eligible in-window submitters, and applies the configured staff exclusion.

## Decisions for review

- **Rank export.** Reuse the old three XLSX buttons and the existing spreadsheet dependency. Gate the controls and on-demand protected roster read with contest `can_manage`. Use rank rows as the export population, preserve official rank order and rank numbers, and join the authorized participant list by user ID for username and nickname. Fail the roster read without generating a file. For a ranked ID missing from the roster, keep the row with its real ID and leave the two name cells empty. Preserve the scoreboard's staff exclusion and avoid exporting student numbers or legal names. Classify solved as `solved_count > 0` and unsolved as `solved_count === 0`.
- **Feedback.** Add an optional `exclude_closed` list parameter, using the same predicate for both total count and page contents. Classic sends it only for the default active filter. Explicit filters use the existing exact status parameter, with explicit status taking precedence if both are supplied. Maintain visibility, self-filtering and existing ordering.
- **Dashboard.** Keep the admin shell and the `monitor:view` route boundary. Use Tailwind and existing PrimeVue components for a compact responsive summary strip, a health and queue section, the verdict and submission charts, then recent errors and audit history. Make the stuck count open an on-demand read-only table backed by `GET /api/admin/monitor/stuck-submissions`. Keep each panel's loading, failure and retry isolated. Reuse existing diagnostics and display only response-backed metrics.

## Separate contract decisions

- Practice CE progress can expose the existing `problem_statistics.ce_count` alongside the other verdict counters. The list response currently omits it. Do not derive it from the remainder of other verdicts.
- Practice WA needs a display decision. The legacy view uses WA for attempted but unsolved and leaves untouched questions blank. The current response supplies only `is_solved`. Adding a current-user attempted indicator preserves the legacy distinction.
- Contest recent update can expose `contest.updated_at` from the existing database column on the overview DTO. Keep the row empty until the contract is approved.
- Submission output supplies the username. Continue using it until the nickname strategy is approved.

## Rollback and risks

The new export and monitor controls can be removed independently. Omission of the proposed feedback parameter retains the current API response. A stale rank and roster can disagree. Export only the rows present in the rank and disclose missing names as empty cells.
