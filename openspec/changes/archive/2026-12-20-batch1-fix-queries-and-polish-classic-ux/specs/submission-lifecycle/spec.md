# submission-lifecycle Spec Delta

## ADDED Requirements

### Requirement: Classic submission views display relative timestamps in Chinese units
Classic submission list and detail views MUST format relative ages using Chinese units (`N分钟前` under 60 minutes, `N小时前` under 24 hours, `N天前` at or above 24 hours) without English abbreviations such as `5h前`.

#### Scenario: Submission submitted 5 hours ago renders in Chinese
- **WHEN** `formatTimeAgo` formats a submission timestamp 5 hours before the current time
- **THEN** it returns `"5小时前"` instead of `"5h前"`
- **AND** timestamps 5 minutes ago and 2 days ago return `"5分钟前"` and `"2天前"` respectively
