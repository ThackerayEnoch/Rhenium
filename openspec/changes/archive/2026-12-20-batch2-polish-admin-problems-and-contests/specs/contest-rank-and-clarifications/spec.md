# Spec Delta

## MODIFIED Requirements

### Requirement: Admin contest statistics aggregate in-window submission outcomes per contest problem
`GET /api/admin/contests/{id}/statistics` MUST require the existing admin read gate plus `FullManage`, `Collaborator`, or `contest:view:all`. It MUST return existing totals and verdict counts for current contest problems in `display_seq` order, including MLE and other statuses.

#### Scenario: Contest staff inspects per-problem submission distribution
- **WHEN** a contest creator or collaborator requests `GET /api/admin/contests/{id}/statistics`
- **THEN** the API returns aggregated in-window verdict breakdowns for each contest problem in `display_seq` order

#### Scenario: Summary and verdict components use one eligible submission set
- **WHEN** submissions occur at both contest boundaries, on current lineup problems and on outside problems, or include in-progress and rejudged rows
- **THEN** only this contest's submissions for current lineup problems that still exist and have `created_at` within the inclusive contest window count
- **AND** eligible submissions are counted by current status in exactly one of AC, WA, TLE, MLE, RE, CE and other, so each stacked sum equals its problem total and the all-problem sum equals the summary total
- **AND** the four totals represent current roster size, distinct eligible submitters, all eligible submissions and AC submissions, and the per-problem pass rate is AC submissions divided by that problem's total with zero for an empty denominator

## ADDED Requirements

### Requirement: Classic contest statistics identifies all verdicts in the per-problem chart
The statistics page MUST show stacked AC, WA, TLE, MLE, RE, CE and other counts per problem, with the contest problem label, per-verdict counts and total identifiable from the tooltip and a text-accessible equivalent.

#### Scenario: Staff inspects a bar with nonzero MLE and other
- **WHEN** the response contains a problem with MLE and other submissions
- **THEN** both appear as distinguishable segments, the tooltip identifies the problem and all counts including zeros and the total, and the values can also be read without pointer hover

### Requirement: Admin contest submission trends use bounded contest-relative buckets
The admin statistics response MUST provide a trend using the same eligible submissions as the totals and count by submission creation time. The trend MUST span the complete scheduled contest using at most 20 consecutive contest-relative buckets, UTC boundaries, explicit zero counts for empty buckets, and an inclusive final end.

#### Scenario: Trend partitions the contest window and reconciles with totals
- **WHEN** a valid schedule has submissions exactly at start, at an internal bucket boundary, at end and outside the schedule
- **THEN** the start belongs to the first bucket, the internal boundary to the later bucket, the end to the last bucket, and outside rows are excluded
- **AND** for normal durations the chart shows all 20 relative steps from 5% through 100%, with zero-count buckets filled, and the sum of bucket counts equals total submissions in the same response

#### Scenario: A long contest or a contest with no submissions produces a bounded chart
- **WHEN** the contest lasts many days, is still running, or has no eligible submissions
- **THEN** the chart keeps the same relative bucket policy and displays each interval's UTC bounds and count, including zero for empty future intervals within the schedule
- **AND** a nonpositive historical window or a server without a trend field yields a distinct unavailable state

### Requirement: Contest managers can inspect a paginated student performance table
The admin statistics page MUST provide a paginated student table only to that contest's FullManage or Collaborator actors who pass the existing admin read gate. Each row identifies one current roster member or eligible submitter and reports the count of distinct lineup problems with AC, the completion rate and eligible attempt count. The read-only table MUST use a deterministic order.

#### Scenario: Roster and eligible submitter sets contribute different rows
- **WHEN** an authorized manager reads an administered contest with an enrolled user who has not submitted, an in-window submitter outside the current roster, and duplicate AC or attempts after AC
- **THEN** both users appear once, zero-activity roster members have zeros, distinct solved counts are per problem, all eligible attempts count, and completion uses the current existing lineup size with 0% when it is empty
- **AND** rows are ordered by solved count descending and user ID ascending across pages, displaying user ID, username and nickname with a neutral missing-account fallback

#### Scenario: Student identities remain restricted while aggregate statistics remain accessible
- **WHEN** a read-only `contest:view:all` viewer, ordinary participant, unrelated staff member or anonymous caller requests student details
- **THEN** the server denies student detail access to callers without that contest's FullManage or Collaborator role under the admin read gate
- **AND** an authorized aggregate-only viewer still sees charts and totals. The student response uses private, no-store caching, and its identity projection contains only user ID, username and nickname. The aggregate and public responses carry no student rows

#### Scenario: Student rows differ from the formal scoreboard
- **WHEN** an authorized manager opens student details for a contest configured to hide admins in rank
- **THEN** statistics includes qualifying managers and other users by the same roster and eligible submission rules, and the formal rank and its Excel exports keep their existing exclusion behavior
