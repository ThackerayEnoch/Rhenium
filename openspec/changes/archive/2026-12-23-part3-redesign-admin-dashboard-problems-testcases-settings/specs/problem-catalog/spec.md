## ADDED Requirements

### Requirement: Classic admin problem list provides clean toolbar spacing, explicit own-only toggle label, and consistent title link styling
`ProblemList.vue` MUST omit dead remote-OJ placeholder spacing and redundant audit hint copy above the table, render a visible clickable label「只显示自己创建的题目」beside the own-problems `ToggleSwitch`, and style problem title links consistently with Classic `StatusIndex.vue` (`text-blue-400 hover:text-blue-600`).

#### Scenario: Admin views the problem list toolbar and table
- **WHEN** an authorized admin opens `/admin/problems`
- **THEN** the header displays the clickable text label「只显示自己创建的题目」beside the switch, the toolbar omits the invisible `+ 添加远程OJ题目` spacer, the audit hint paragraph above the table is absent, and problem titles render in Classic link blue (`text-blue-400 hover:text-blue-600`)
