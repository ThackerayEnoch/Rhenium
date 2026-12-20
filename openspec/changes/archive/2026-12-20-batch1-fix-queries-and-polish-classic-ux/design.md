# Design

## Context

See [proposal.md](./proposal.md) for motivation and Batch 1 scope (items #1, #2, #3, #4, #5, #11, #18, #24, #25 of Item 47).

Verified repository state (`HEAD a1ee568c`):
- **Exhaustive `Query<...>` audit**: Across all 110 OpenAPI operations, exactly 3 query structs use `#[serde(flatten)]` (`AdminUserListQuery`, `OnlineUsersQuery`, `LoginLogQuery`, all in `rhenium-user`). Pagination validation runs in `admin/service.rs:71` and `security/service.rs:48, 127`. Because `axum::extract::Query` uses `serde_urlencoded`, `#[serde(flatten)]` buffers fields through `deserialize_any` as strings, breaking `u32`, `Option<i64>`, and `Option<bool>` deserialization and invalidating `#[serde(deny_unknown_fields)]`.
- **SPJ compile 503 & `dotenvy` semantics**: Both `rhenium-api/src/main.rs:36` and `rhenium-judger/src/main.rs:15` call `dotenvy::dotenv()`, where external environment variables take precedence over `.env` and within `.env` the **first** declaration of a duplicate key wins (`dotenvy/src/lib.rs:66-70`). `config.rs:841-843, 984-986` treat empty/whitespace values as `None`, causing `checker_compile.rs:60-69` to fail closed with HTTP 503. Simply appending a second line at EOF cannot fix a pre-existing empty `JUDGER_INTERNAL_TOKEN=` assignment.
- **Checker modal stale-response handling**: `features/admin/problemEditor.ts:133-146` discards stale compile responses when draft code or language changes during an in-flight request; therefore the modal cannot infer compile success from the absence of `diagnostic` alone.
- **Scoreboard vs enrollment roster**: `frontend/package.json:38` already includes `"xlsx"`. `GET /api/contests/{id}/rank` (`rhenium-contest/src/rank/scoreboard.rs:38-60`) returns all scoreboard rows (excluding hidden admins when `hide_admin_in_rank` is true and including non-enrolled submitters when present), so the scoreboard is distinct from the raw `contest_user` roster.
- **Issues filter**: `IssueListQuery` (`rhenium-user/src/issue/dto.rs:57-65`) currently accepts `status: Option<i16>` (`0..=4`, where `4` is closed) without an exclude-closed filter.

## Goals / Non-Goals

**Goals:**
- Fix all 3 broken admin query extractors with real URI-deserialization and service-validation tests covering typed integers, booleans, defaults, invalid ranges, and unknown-field rejection.
- Keep `JUDGER_INTERNAL_TOKEN` fail-closed in runtime services while ensuring local dev scripts write/repair a single effective per-environment random token in `.env` (compatible with `dotenvy` first-wins semantics) and warn cleanly on empty external env variables.
- Deliver all 5 Classic UI polish items (#1–#5) plus draft-accurate checker modal feedback (#11) with cohesive helper modules (`<= 500` lines per file) and full Vitest coverage.

**Non-Goals:**
- Changing fail-closed HTTP 503 behavior when `JUDGER_INTERNAL_TOKEN` is absent or empty at runtime.
- Turning `#4` scoreboard Excel export into a separate raw enrollment-roster endpoint (export strictly uses the current full scoreboard rows returned by `/api/contests/{id}/rank`).
- Modifying `GET /api/issues` authorization/visibility rules or pre-existing baseline test debt (`App.test.ts`, `classic.spec.ts`).

## Decisions

### 1. Flatten the 3 `rhenium-user` Query Structs
- **Decision**: Replace `#[serde(flatten)] pub page: ...` in `AdminUserListQuery`, `OnlineUsersQuery`, and `LoginLogQuery` with flat `Option<u32>` / `Option<i64>` fields matching `ProblemListQuery` and `ContestHallQuery`, keeping `#[serde(deny_unknown_fields)]` and adding conversion methods (`page_query(&self) -> PageQuery`, `cursor_query(&self) -> CursorPageQuery`) invoked in `admin/service.rs:71` and `security/service.rs:48, 127` (and handlers as needed) while preserving `.validate()` and exact defaults (`page = 1`, `page_size = 20`, `size = 20`).
- **Rationale**: Eliminates `serde_urlencoded` `deserialize_any` buffering, restores real `deny_unknown_fields` enforcement, and preserves existing pagination bounds and OpenAPI schemas.

### 2. Local `JUDGER_INTERNAL_TOKEN` Repair Helper & Draft-Accurate Checker Modal Feedback (#11)
- **Decision**:
  - Add a shared idempotent shell helper (e.g., `scripts/lib/env-token.sh`) sourced by `scripts/bootstrap-dev.sh`, `scripts/infra-up.sh`, and `scripts/rhenium.sh`:
    - When `.env` is missing, copy `.env.example` first, then normalize `JUDGER_INTERNAL_TOKEN` if it still holds an empty value or placeholder.
    - When `.env` exists:
      1. If `JUDGER_INTERNAL_TOKEN` is completely absent, generate a fresh per-environment random hex token (32 random bytes, never using the public `.env.example` constant as an actual local credential) and append `JUDGER_INTERNAL_TOKEN=<generated>`.
      2. If `.env` contains an empty assignment (`JUDGER_INTERNAL_TOKEN=` or whitespace-only) and no non-empty assignment, replace it **in place** with `JUDGER_INTERNAL_TOKEN=<generated>` so `dotenvy`'s first-declaration-wins rule reads the non-empty value.
      3. If `.env` already has a non-empty custom value (even if preceded by an earlier empty assignment), preserve that exact custom value and remove any shadowing leading empty `JUDGER_INTERNAL_TOKEN=` lines so `dotenvy` reads the custom value without rewriting an already-clean file on repeat runs.
    - If the caller's **external shell environment** sets `JUDGER_INTERNAL_TOKEN` to empty (`${JUDGER_INTERNAL_TOKEN+x}` is set and trimmed value is empty), print an actionable warning noting that an empty external variable overrides `.env`, without printing any token value.
  - Document `JUDGER_INTERNAL_TOKEN` in `config/api.example.toml` header comments alongside `config/judger.example.toml`, and log a structured `tracing::warn!` on `rhenium-api` startup when `judger_internal_token` is `None` (keeping fail-closed HTTP 503 intact).
  - In `features/admin/problemEditor.ts` & `ProblemEdit.vue`: track explicit compile-success feedback scoped to the current checker draft (`spj_code` + `spj_language` + `judge_mode`), setting it ONLY when the active draft's compile response resolves `ok === true`, clearing it immediately whenever code/language/mode changes, ignoring late responses from superseded drafts, and rendering both inline modal confirmation and error diagnostics cleanly.
- **Rationale**: Respects `dotenvy` first-wins + external-env precedence, avoids hardcoding public placeholder secrets, keeps runtime fail-closed 503 untouched, and prevents stale compile responses from misreporting success.

### 3. Backward-Compatible `exclude_closed` Issue Filter (#5)
- **Decision**:
  - Add `pub exclude_closed: Option<bool>` to `IssueListQuery` (`rhenium-user/src/issue/dto.rs`) and expose it in OpenAPI params (`issue/mod.rs`).
  - In `issue/service.rs`, apply `AND ($status::smallint IS NULL OR i.status = $status) AND (NOT COALESCE($exclude_closed, FALSE) OR i.status <> 4)` to both count and list queries (default `false`).
  - In `frontend/src/features/issues/catalog.ts` and `IssueReport.vue`: default `showClosed = ref(false)`. Send `exclude_closed: !showClosed.value && status.value !== 4 ? true : undefined` so default loading hides closed issues, toggling `"显示已关闭"` reveals them, and explicitly picking `已关闭 (4)` always displays closed issues.
- **Rationale**: Backward-compatible API extension with zero schema migration and predictable UX.

### 4. Verdict Narrow-Bar Status Colors, Tag Toggle, and Chinese Relative Time (#1, #2, #3)
- **Decision**:
  - **#1 (`ProblemsPage.vue`)**: Give each verdict item an explicit `badgeClass` for the `< 20%` centered overlay pill matching its status color: `AC` green (`bg-[#10b981] text-white`), `WA` red (`bg-[#f56c6c] text-white`), `TLE`/`MLE` black (`bg-black text-white`), `RE` purple (`bg-[#9c3dcd] text-white`), `CE` yellow (`bg-[#eab308] text-gray-900`). Preserve strictly proportional bar widths and `>= 20%` inner bar labels.
  - **#2 (`features/problems/catalog.ts`, `ProblemsPage.vue`)**: In `selectTag(tagId)`, toggle `tag_id` to `undefined` when `query.value.tag_id === tagId`, always resetting `page = 1`. Visually highlight the active tag (`aria-pressed="true"` + distinct active ring/fill).
  - **#3 (`submissions/presentation.ts`)**: Change `${Math.floor(minutes / 60)}h前` to `${Math.floor(minutes / 60)}小时前` (keeping `${minutes}分钟前` and `${Math.floor(minutes / 1440)}天前`), automatically updating both `StatusIndex.vue` and `StatusDetail.vue`.

### 5. Admin Contest Scoreboard Excel Export (#4)
- **Decision**:
  - Extract pure helper `frontend/src/themes/classic/pages/contests/rankExport.ts` using installed `xlsx`, reusing the existing `sequenceLabel` helper for problem column headers (`A..Z`, `AA..`).
  - Pass `:contest-title="homework.title"` from `homeworkDetail.vue` to `RankingComponent.vue`.
  - Render `导出已做名单`, `导出未做名单`, and `导出全部名单` buttons in the top-right header of `RankingComponent.vue` ONLY when `props.canManage` is true.
  - **Scope & rank preservation**: Export operates on the **full current scoreboard rows** (`rank.rows` across all pages, not restricted to the currently visible DataTable page; hidden admins remain excluded as returned by `/rank`). Attach each row's **original 1-based scoreboard rank** BEFORE filtering (`solved`: `solved_count > 0`; `unsolved`: `solved_count === 0`; `all`: all rows) so e.g. the first row of `导出未做名单` retains its original scoreboard rank instead of being renumbered to `1`.
  - Build a fresh header array per call (`['排名', '用户名', '姓名', '解题数', '总罚时', ...problems.map((p) => sequenceLabel(p.display_seq))]`), format cells cleanly (`solved` with `wrong_tries == 0` -> `${solved_time_mins}`; `solved` with `wrong_tries > 0` -> `${solved_time_mins}(-${wrong_tries})`; unsolved with `wrong_tries > 0` -> `(-${wrong_tries})`; unattempted -> `''` — never `"null"`), produce header-only sheets when the filtered set is empty, and sanitize filenames safely.

## Risks / Trade-offs

- **[Risk] Existing local `.env` has a shadowing empty `JUDGER_INTERNAL_TOKEN=` or external empty env var** → Mitigated by in-place replacement + shadowing-line removal in `scripts/lib/env-token.sh`, warning on empty external env, and `dotenvy`-verified isolated tests.
- **[Risk] `#[serde(deny_unknown_fields)]` now actively rejects unknown query params on the 3 fixed admin endpoints** → Verified all frontend callers (`users.ts`, `security.ts`, `ip.ts`) send only declared query parameters.
- **[Risk] Scoreboard rows may differ from raw enrollment roster when `hide_admin_in_rank` is true or non-enrolled submitters exist** → Scoped explicitly to full current scoreboard rows (`rank.rows`) without silently expanding backend API surface.
