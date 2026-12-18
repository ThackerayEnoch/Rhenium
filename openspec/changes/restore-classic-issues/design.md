# Design

## Context

The V07 plan and each adaptation below were approved in chat before implementation. The legacy layout registers `src/issue/routes/IssueRoute.ts` and mounts the three feedback views in its main outlet.

## Goals and scope

Restore the old layout, markup, PrimeVue components, Markdown toolbars and responsive behavior. Keep business logic in `features/issues`, route registration in the existing application, and the current service as the authorization and validation boundary. Keep V08 and general status-page work in their own batches.

## Decisions

- `AppTopBar.vue:51–56,122–130,144–175` restores the old bug icon and feedback entry after contests using the existing layout, slots and styles. All three PageIds map to the same active item, including detail and direct entry.
- `IssueReport.vue:17–24,84–109,161–170` uses A69 with server paging, A81 tags, and a single status filter in the old sidebar position. All covers closed issues too. The old scope control routes guests through sign-in and returns to their filtered list.
- `IssueCreate.vue:12–15,39–43,149,181–215` uses title validation up to 64 Unicode characters, optional description and tags, the real tag catalog and existing default issue priority and visibility. Preserve guide structure with Rhenium branding. Return to the list after creation. Remove the inactive legacy editor save icon at lines 132–145 as separately approved. Creation remains on the form submit action.
- `IssueDetail.vue:43–74` retains the generic avatar and comment layout. Resolve public nicknames once per distinct commenter in the loaded detail. Keep author text empty when unavailable and omit the legacy role badge. Guests sign in from the comment area with a return route.
- `IssueDetail.vue:22–29,58–74` uses ownership, current issue state and the existing `issue:manage` permission (including the sysadmin override) for affordances. An owner edits or closes their open issue. Managers can edit across states, set priority and status, reopen, and comment on closed issues. Only managers see deletion in the issue header and comment headers, with confirmation. The service continues to decide visibility and writes.
- `IssueCreate.vue:218–279` and `IssueDetail.vue:244–300` stage local image previews until submitting. Upload each image with A82 using `file`, replace its temporary URL with the validated A83 URL, retain successful uploads on partial failure and dispose temporary URLs. Load saved images only from the same-origin issue path. Indicate that uploaded images remain publicly accessible even if the issue is hidden.

## Approved mobile comparison adjustments

- At 390px, retain the natural narrowing and wrapping of the list after replacing the legacy multi-select status filter. Keep the filter, tag, and pagination positions.
- Use the existing 768px layout breakpoint for the detail header. Below it, place the issue actions after the title and metadata, aligned to their left edge, and let the actions wrap. At 768px and above, retain the legacy right-side action placement.

## Risks and verification

Hidden issues and missing issues have the same 404 surface. Clear old issue data across route and identity changes. Test safe Markdown in all editor and preview surfaces, validation, drafts after interrupted uploads, and authorized actions. Compare against the mounted legacy views and record equivalent datasets, roles, responsive views, approved differences and unverified cases.
