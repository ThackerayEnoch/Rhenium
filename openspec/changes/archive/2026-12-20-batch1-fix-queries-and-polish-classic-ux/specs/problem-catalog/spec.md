# problem-catalog Spec Delta

## MODIFIED Requirements

### Requirement: Classic problem catalog displays 6-color attempt status tags and 6 readable two-decimal verdict bars
The Classic problem catalog MUST render `user_status` as a 6-color Tag (`AC` green, `WA` red, `TLE`/`MLE` black, `RE` purple, `CE` yellow; omitted when `null`) and render all 6 verdict progress bars (`AC/WA/TLE/MLE/RE/CE`, yellow-filled `CE`) with two-decimal percentages (`0.00%`) centered inside normal-width fills and on a status-colored centered badge for zero/narrow fills without distorting bar proportions.

#### Scenario: Classic problem list renders user status tag and readable verdict bars across zero, narrow, and full ratios
- **WHEN** the Classic problem list renders rows with mixed `user_status` values (`null`, `AC`, `WA`, `TLE`, `MLE`, `RE`, `CE`) and verdict ratios `0/0`, `0/10`, `1/80`, and `10/10` (including `ce_count > 0`)
- **THEN** unattempted rows render no status Tag, attempted rows render the matching color Tag, and all 6 bars display readable `0.00%`, `0.00%`, `1.25%`, and `100.00%` text without `NaN` with narrow/zero centered badges colored to match each verdict status while keeping filled widths strictly proportional

## ADDED Requirements

### Requirement: Classic problem catalog tag filter toggles off when the active tag is clicked again
Clicking a tag in the Classic problem catalog MUST filter by that `tag_id` (resetting to page 1) and visually highlight it as active; clicking the currently active tag again MUST clear `tag_id` and reload the unfiltered page 1 catalog.

#### Scenario: Clicking an active problem tag clears the tag filter
- **WHEN** a user clicks tag `DP` to filter the problem list and clicks `DP` a second time
- **THEN** the first click requests `GET /api/problems` with `tag_id = DP` and marks `DP` active, and the second click clears `tag_id` and reloads page 1 without a tag filter

### Requirement: Local dev scripts ensure one effective random JUDGER_INTERNAL_TOKEN and checker modal tracks active-draft compile state
Local dev scripts MUST ensure `.env` holds one effective per-environment random `JUDGER_INTERNAL_TOKEN` (appending only if absent, replacing empty assignments in place, removing leading empty lines that shadow a custom non-empty value, and warning without printing secrets when an external env var is empty) while keeping runtime HTTP 503 fail-closed. The Classic checker modal MUST show compile-success confirmation only for the active draft's `ok: true` result.

#### Scenario: Env helper repairs missing, empty, or shadowed JUDGER_INTERNAL_TOKEN idempotently
- **WHEN** the local `.env` helper runs on files with (a) missing key, (b) empty assignment, (c) custom non-empty value, or (d) a leading empty line followed by a custom non-empty value
- **THEN** real `dotenvy` loading yields a consistent non-empty token for both `rhenium-api` and `rhenium-judger` (preserving custom values and generating a random token otherwise), a repeat run leaves `.env` unchanged, and runtime services without a configured token still fail closed with HTTP 503

#### Scenario: Checker modal reports compile success only for the current draft snapshot
- **WHEN** an editor compiles SPJ or interactive code in `ProblemEdit.vue`
- **THEN** an `ok: true` response for the active draft shows compile-success feedback inside the modal, a failure response shows the diagnostic, editing code or language immediately clears prior success feedback, and a late `ok: true` response from a superseded draft does not falsely report success
