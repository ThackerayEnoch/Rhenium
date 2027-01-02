# classic-global-notifications Specification

## Purpose

Defines the Classic and Admin frontend global notification contract using a single PrimeVue 4 TopCenter `Toast` stack, non-overlapping persistent session recovery alerts, single-fire error ownership, safe 4xx backend message surfacing, and removal of layout-shifting inline text alerts.

## Requirements

### Requirement: Classic and Admin user feedback uses a single PrimeVue TopCenter Toast stack with severity presets
`App.vue` MUST mount one `top-center` PrimeVue `<Toast>` (`top >= 5rem`, `z-index >= 2000`) for all `useNotify()` feedback and persistent session recovery alerts, and MAY mount one group-isolated `bottom-right` `<Toast>` exclusively for persistent contest alerts. Operation and API feedback MUST fire once in `top-center` rather than inline text alerts, while preserving page recovery actions.

#### Scenario: Simultaneous session recovery alert and ordinary error toast stack without overlap or cross-clearing
- **WHEN** a persistent session restore/logout warning (with retry button) and an ordinary operation error toast are active simultaneously on narrow mobile or desktop viewports
- **THEN** both messages render vertically inside the single TopCenter `<Toast position="top-center" />` stack below the fixed top navigation bar with zero overlap against the navbar or each other and the session retry button remains visible and clickable
- **AND** resolving or clearing the session warning removes only the session message instance without dismissing ordinary operation toasts

#### Scenario: Dedicated bottom-right contest alert stack stays isolated from TopCenter operation and session toasts
- **WHEN** a persistent contest announcement or clarification alert renders in the dedicated `bottom-right` `<Toast>` group while a `useNotify()` operation toast or session recovery warning is active in the `top-center` `<Toast>` group
- **THEN** `useNotify()` and session recovery alerts render exclusively in the `top-center` container and never in the `bottom-right` container
- **AND** dismissing, replacing, or clearing contest alerts upon reading or leaving the contest removes only the targeted `bottom-right` contest alert messages without dismissing any `top-center` operation or session toasts

#### Scenario: Admin and Classic mutation feedback fires once in TopCenter Toast without inline layout text
- **WHEN** an action succeeds or fails on Classic or Admin pages (including login/register/password, profile, problems, submissions, contests, issues, admin problem list/editor/testcases, tags, contests, users, user import, IP whitelist, online users, notices, system settings, rejudge, and monitor views)
- **THEN** exactly one TopCenter PrimeVue Toast is emitted per failure/success (no duplicate toast between request composables and page watchers) with the matching severity preset
- **AND** no ad-hoc inline alert paragraph or inline action-feedback `<Message>` shifts page layout

#### Scenario: Structural non-toast surfaces and page recovery actions remain intact
- **WHEN** the application encounters a fatal Vue render crash (`ErrorState.vue`), an async route/table loading state (`LoadingState.vue` / spinners / DataTable `#empty`), a page-level load failure recovery action (such as retry/back buttons on `StatusDetail.vue`, `AccessDenied.vue`, or polling retry in `ProblemSubmission.vue`), multi-line GCC checker compiler stderr (`<pre>` inside the checker modal), or an interactive settings conflict/repair panel (`SettingsConflict.vue` / `SettingsRepair.vue`)
- **THEN** those structural surfaces and recovery actions remain rendered and operable while corresponding error/status notifications fire through TopCenter Toast

### Requirement: Frontend API errors surface safe 4xx backend messages while sanitizing 5xx failures
`frontend/src/api/errors.ts` (`ApiError` and `unwrap`) MUST retain a trimmed non-empty `serverMessage` from `body.message` on `4xx` responses for display via TopCenter Toast, and MUST omit raw `message` strings on `5xx` responses.

#### Scenario: 400 validation error surfaces the backend field reason while 500 stays sanitized
- **WHEN** an API call returns HTTP 400 with `{ code: "VALIDATION_FAILED", message: "时间限制需在 100 至 30000 ms 之间", trace_id: "..." }`
- **THEN** `unwrap()` throws `ApiError` carrying `serverMessage = "时间限制需在 100 至 30000 ms 之间"` and the UI displays that reason in a TopCenter `error` Toast
- **AND** when an API call returns HTTP 500 with an internal message, `ApiError.serverMessage` is omitted and the UI shows only the generic safe retry message
