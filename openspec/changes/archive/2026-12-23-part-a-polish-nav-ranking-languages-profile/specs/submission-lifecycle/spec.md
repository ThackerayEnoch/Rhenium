## MODIFIED Requirements

### Requirement: Classic submission list prefixes display ID and judge result dialog displays testcase progress
`StatusIndex.vue` MUST render each problem cell in one column as `<displayId> <title>` separated by a single space (falling back to internal ID when `problem_display_id` is absent, or contest sequence label inside a contest), and render a centered PrimeVue + Tailwind empty-state panel with an icon when no submissions match. `ProblemSubmission.vue`'s judge dialog MUST display live testcase progress (`completed_cases` / `total_cases`, falling back to `passed_cases`).

#### Scenario: Status list displays display ID before problem title and judge dialog shows executed case count
- **WHEN** `StatusIndex.vue` renders a practice submission with `problem_display_id = "P1000"` and `problem_title = "Hello World"`, and `ProblemSubmission.vue` polls a `Judging` status with `completed_cases = 3`, `passed_cases = 2`, `total_cases = 10`
- **THEN** `StatusIndex.vue` renders `"P1000 Hello World"` in the problem column
- **AND** the judge result dialog displays that 3 of 10 testcases have run (`已运行 3 / 10 个测试点`) while polling

#### Scenario: Empty contest or practice submission list renders styled centered empty state
- **WHEN** `StatusIndex.vue` finishes loading with zero matching submissions inside a contest or practice view
- **THEN** the table `#empty` slot renders a centered PrimeVue + Tailwind empty-state panel containing an icon, clear title, and contextual guidance rather than a bare single text line
