# Proposal: Expose Contest `open_case_result` Toggle Under Advanced Settings

## Problem

In Rhenium, contest submissions follow `contest.open_case_result` (overriding each problem's own `open_case_result` flag), and non-privileged participants cannot view per-case verdict breakdown (`submission_case` rows) when `contest.open_case_result` is `false`.

Although the backend API (`POST /api/admin/contests`, `GET /api/admin/contests/{id}`, `PUT /api/admin/contests/{id}`), database schema, OpenAPI contract (`contracts/openapi.json`), and submission detail authorization (`contest_meta` epoch invalidation) already support `contest.open_case_result`, the Classic admin contest create/edit/copy form (`ContestForm.vue` + `contestForm.ts`) does not expose a control for `open_case_result`:
- Fresh contest creation hardcodes `open_case_result: false`.
- Editing an existing contest overwrites `open_case_result` with `latest.open_case_result` on `PUT /api/admin/contests/{id}`, making it impossible for teachers/administrators to enable or disable per-case verdict visibility from the UI.

Owner instruction (`a14ac16b` / `dddabe88`): keep contest test-case verdict breakdown off by default, allow enabling it on demand, and place the toggle under「高级设置」in the Classic contest form.

## Change Level

**Level 2 (Frontend feature + durable OpenSpec specification update)**.
- Modifies durable user-visible admin contest configuration behavior specified in `contest-problems-and-collab`.
- Does not change backend API routes, database schema, RBAC policies, or generated OpenAPI/TypeScript contracts.
- Requires `bot:GPT6.3` `PLAN_APPROVED` and explicit Owner pre-implementation review before editing frontend source code.

## Scope

- **In scope (Frontend only — Gemini)**:
  - `frontend/src/features/admin/contestForm.ts`: add reactive `openCaseResult` state (default `false` on fresh create, hydrated from `current.open_case_result` on edit and copy), wire it into create/update payloads and `savedCore` dirty detection, compare `openCaseResult` against the last confirmed baseline (`detail.value.open_case_result`) on edit so only a net local toggle sends the draft value while an untouched (or toggled-then-reverted) switch preserves `latest.open_case_result` from the pre-update `GET`, continue preserving `latest.code_share`, and synchronize `openCaseResult`, `detail.value`, and `savedCore` to the actual `sentCore` after confirmation (without advancing baselines on failure).
  - `frontend/src/themes/classic/pages/admin/contest/ContestForm.vue`: render a PrimeVue `ToggleSwitch` under the `v-if="canEditCore"`「高级设置」collapsed section with an accessible label (`是否开放测试点判题详情`) and brief explanation that enabling it allows ordinary participants to inspect per-case judge results (overriding per-problem settings).
  - `frontend/src/themes/classic/pages/admin/contest/ContestForm.test.ts`: add unit/component tests covering default `false` on fresh create, toggling under collapsed「高级设置」on create, edit hydration and explicit toggling of `open_case_result`, concurrent server flip preservation in both directions (`true → latest false` and `false → latest true`) when editing another core field without a net toggle change (plus toggle-and-revert treated as unchanged), preserving `latest.code_share`, skipping redundant `PUT` on a second save, untouched edit skipping `PUT`, copy hydration + override, failure retention, and roster-only collaborator isolation.
- **Out of scope**:
  - Exposing `code_share` in the contest form (remains preserved as `false` on fresh create, source value on copy, and `latest.code_share` on edit).
  - Any backend Rust code, PostgreSQL migrations, `contracts/openapi.json`, or `frontend/src/api/generated/schema.d.ts`.
  - Any changes to `ContestList.vue` / `contests.ts` (which already preserves `current.open_case_result` on visibility toggles) or `StatusDetail.vue` (which already renders「测试点详情」whenever `submission.can_view_cases && submission.cases?.length`).

## Affected Capabilities

- `contest-problems-and-collab` (modified requirement: Classic contest form advanced settings group).

## Acceptance Criteria

1. Fresh contest create starts with「高级设置」collapsed and `open_case_result` set to `false`; saving without changing it sends `open_case_result: false`.
2. Turning on「是否开放测试点判题详情」under「高级设置」and collapsing the section preserves the value and submits `open_case_result: true` on `POST /api/admin/contests`.
3. Opening an existing contest or copying a contest hydrates `openCaseResult` from `current.open_case_result` while keeping「高级设置」initially collapsed.
4. On edit:
   - When the user makes a net change to `open_case_result` relative to the last confirmed value (`detail.value.open_case_result`), `PUT /api/admin/contests/{id}` submits the user's toggled value.
   - When the user edits another core field (e.g. title) without a net change to `open_case_result` (including untouched or toggled-and-reverted), `PUT /api/admin/contests/{id}` uses `latest.open_case_result` from the pre-update `GET` (preventing stale drafts from reopening or closing per-case results changed concurrently by another admin), while still preserving `latest.code_share`.
   - After confirmed update, `openCaseResult`, `detail.value`, and `savedCore` sync to the actual `sentCore` so expanding「高级设置」displays the confirmed value and a subsequent Save without new edits sends no redundant core `PUT`; on update failure, the draft is retained without advancing baselines.
5. On edit, leaving `open_case_result` and other core fields unchanged sends no core `PUT` when saving roster-only changes.
6. Roster-only collaborators (`canManage && !canEditCore`) never see「高级设置」or the `open_case_result` toggle.
