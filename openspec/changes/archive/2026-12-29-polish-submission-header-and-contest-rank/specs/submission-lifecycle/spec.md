## ADDED Requirements

### Requirement: Code submission dialog header displays problem badge and title
`ProblemSubmission.vue` MUST render the problem badge alongside the truncated problem title (with full-title hover tooltip) next to `代码提交` whenever `title` is supplied, while continuing to render `题目 #<id>` cleanly for callers omitting `title` and `display_id`.

#### Scenario: Code submission dialog header displays problem badge and title for practice and contest problems
- **WHEN** a user opens the code submission dialog on a practice problem (`id = 2522`, `title = "两数之和"`) or a contest problem (`id = 2522`, `display_id = "A"`, `title = "两数之和"`)
- **THEN** the dialog header renders `代码提交`, the problem badge (`题目 #2522` or `题目 A`), and the problem title (`两数之和`, truncated cleanly with full-title tooltip)
- **AND** callers omitting `title` and `display_id` continue rendering `题目 #<id>` without error
