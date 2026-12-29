## MODIFIED Requirements

### Requirement: Classic contest scoreboard displays username, nickname, and server-anchored refresh countdown
The Classic contest ranking view MUST render a full-width scrollable table (freezing visible summary columns above scrolled problem columns at `>= 768px` and unfreezing below `768px`), hide `用户名` by default behind a `显示用户名` toggle, enable `自动刷新` by default while hiding manual `刷新`, keep a fixed-width countdown/ready status pill, support `总时间` in minutes or `HH:MM`, render full-bleed verdict cell backgrounds without vertical gaps, and allow mouse drag-to-scroll across the problem columns.

#### Scenario: Classic ranking view gates manual refresh until cache expiry and tolerates missing timestamps
- **WHEN** `RankingComponent.vue` loads a rank response with `cache_expires_at` 4 seconds after `server_time` and the user turns `自动刷新` off
- **THEN** the manual `刷新` button becomes visible, stays disabled showing `"数据更新倒计时: 4秒"` counting down once per second, and transitions to enabled with `"可获取最新数据"` upon reaching `0` while keeping constant pill width so adjacent toolbar controls do not shift
- **AND** when `cache_expires_at` or `server_time` is missing or unparseable, the view shows `"可获取最新数据"`, schedules zero timers, and enables manual refresh with no `NaN` text

#### Scenario: Opt-in auto-refresh reloads once after a positive countdown expires and resets on contest switch
- **WHEN** `RankingComponent.vue` loads a scoreboard with a positive server-anchored cooldown
- **THEN** `自动刷新` defaults to on, hides the manual `刷新` button, automatically triggers one scoreboard reload upon reaching `0`, and resumes with one reload if re-enabled after a positive countdown expired while off
- **AND** switching `contestId` cancels previous timers and keeps `自动刷新` on without letting an old contest timer trigger a request for the new contest
- **AND** when `cache_expires_at` is missing, invalid, or already at or before `server_time`, auto-refresh does NOT trigger an immediate reload loop

#### Scenario: Username column is hidden by default and toggled on demand
- **WHEN** `RankingComponent.vue` loads a contest scoreboard
- **THEN** the `显示用户名` toggle defaults to off and the table displays `['排名', '姓名', '总时间', 'AC']` without `用户名`
- **AND** toggling `显示用户名` on displays `用户名` between `排名` and `姓名` with aligned frozen columns on desktop

#### Scenario: Total penalty time switches between minutes and HH:MM
- **WHEN** a user switches the `总时间` display format between `分` (default) and `时:分`
- **THEN** both the table `总时间` column and the personal summary strip update cleanly between raw minutes and `HH:MM` while keeping the `last_ac_at` hover tooltip

#### Scenario: Problem columns area supports mouse drag-to-scroll without breaking clicks or bleeding over frozen columns
- **WHEN** a user presses and drags horizontally inside the right-hand problem columns area beyond the drag threshold
- **THEN** the table scrolls horizontally by the drag delta and suppresses accidental link navigation on mouse release
- **AND** frozen summary columns remain layered above scrolled problem cells with opaque backgrounds so scrolled cell text (such as `1 try`) never paints over `姓名`
- **AND** verdict cell backgrounds (First Blood, AC, WA) fill the full `<td>` height with zero top/bottom gaps even when sibling cells in the same row are taller
- **AND** normal clicks navigate normally and summary columns keep standard text selection

#### Scenario: Scored-attempt counts, search, filter, problem headers, and locate-me preserve original ranks
- **WHEN** a problem has four participants on the scoreboard—zero submissions, CE-only (`is_solved=false, wrong_tries=0`), two WAs (`wrong_tries=2`), and one AC (`is_solved=true`)—and the user searches or selects `仅看有计分记录` (`is_solved || wrong_tries > 0`)
- **THEN** the problem header links to `ContestProblem`, exposes `problem.title` and scored-attempt scope on hover, and displays `1 / 2` (`AC / 计分尝试人数`, deduplicated per participant across the full scoreboard)
- **AND** `仅看有计分记录` filters to the 2 scored participants (WA + AC) while preserving original 1-based full-scoreboard ranks, leaving header counts and full-scoreboard Excel exports unchanged, and resetting pagination to page 1
- **AND** clicking `定位到我` clears active search/filter if needed, navigates to the current user's page, and highlights and scrolls to their row

#### Scenario: Responsive frozen columns preserve narrow-screen access to all problem columns
- **WHEN** the scoreboard renders inside `homeworkDetail.vue` on desktop (`>= 768px`) versus a narrow mobile viewport (`375px`) with long nicknames and multiple problems in light or dark mode
- **THEN** `homeworkDetail.vue` preserves standard container padding (`p-6 my-3`)
- **AND** desktop freezes the visible summary columns with bounded widths, higher `z-index`, and opaque theme backgrounds so scrolled problem cells never bleed through
- **AND** narrow viewports unfreeze summary columns so horizontal scrolling allows viewing and clicking both the first and last problem columns without occlusion

#### Scenario: Error and empty states render clear recovery guidance
- **WHEN** loading the scoreboard fails initially or returns zero matching rows
- **THEN** initial load failure renders an error message alongside a retry button
- **AND** an empty scoreboard renders a styled empty state while an empty search/filter result offers a one-click filter reset
