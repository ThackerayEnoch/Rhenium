# contest-rank-and-clarifications Spec Delta

## ADDED Requirements

### Requirement: Classic contest scoreboard provides admin-only solved, unsolved, and full Excel export actions
When `canManage` is true, `RankingComponent.vue` MUST render `导出已做名单`, `导出未做名单`, and `导出全部名单` buttons in the top-right header, exporting from the full current scoreboard rows (all pages, keeping hidden admins excluded) while preserving original 1-based scoreboard ranks before filtering (`solved_count > 0`, `solved_count === 0`, or all), reusing `sequenceLabel` for problem columns, and omitting `"null"` text. Non-managers MUST NOT see these buttons.

#### Scenario: Contest manager exports solved, unsolved, and full scoreboard workbooks preserving original ranks
- **WHEN** a manager views a multi-page contest scoreboard with solved (`solved_count > 0`) and unsolved (`solved_count === 0`) rows and triggers solved, unsolved, and full Excel exports
- **THEN** each export covers all scoreboard pages (never re-introducing hidden admins), preserves original scoreboard ranks (so the first unsolved row keeps its original rank), formats unsolved cells without `"null"`, produces a header-only sheet when empty, and hides export buttons from non-managers
