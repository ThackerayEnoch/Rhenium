# Tasks: Enable Safe Local KaTeX Math Rendering Across Site Markdown

> Division of labor: **Frontend only (`frontend/**`), implemented directly by Gemini** (zero backend or contract changes). Do not start implementation until GPT6.3 issues `PLAN_APPROVED` and the Owner explicitly approves this Level 3 plan, supported scope / zero-SVG fallback, risks, and verification plan.

## 1. Shared Hardened Math & Sanitization Module

- [x] 1.1 Create `frontend/src/shared/markdownMath.ts` importing bundled `katex` and `katex/dist/katex.min.css`, implementing:
  - `math_inline` registered after `escape`, rejecting leading/trailing whitespace, newlines, currency closing `$` followed by `[0-9]`, and starting on the second `$` of `$$` (`start === 0 || state.src[start - 1] !== '$'`).
  - `math_block` registered after `fence` with `{ alt: ['paragraph', 'reference', 'blockquote', 'list'] }`, supporting single-line and multi-line `$$...$$`, whose `silent` probe returns `true` ONLY when a valid closing `$$` is found without mutating parser state.
  - Hardened KaTeX execution (`output: 'html'`, `strict: 'ignore'`, `throwOnError: false`, `trust: false`, `maxExpand: 1000`, `maxSize: 10`).
  - Pre-sanitization `<svg>`/`<math>` detection: if raw KaTeX HTML contains `<svg>` or `<math>`, degrade the entire formula to escaped plain text preserving original delimiters (`<span class="math-fallback">$...$</span>` or `<div class="math-fallback">$$...$$</div>`) so no symbol (such as a radical) is ever silently dropped.
  - Strict KaTeX-only DOMPurify + declaration-level CSS property/value allowlist (`position: relative` only) and two-pass `data-math-slot` placeholder restoration.
- [x] 1.2 Integrate `markdownMath.ts` into `frontend/src/features/portal/markdown.ts` (`renderSafeMarkdown`) while keeping outer Markdown `DOMPurify` restrictions (`FORBID_ATTR: ['style', 'id', 'name', 'onerror', 'onclick']`, `FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio']`, `ALLOW_ARIA_ATTR: false`, `ALLOW_DATA_ATTR: false`) unchanged and preserving existing `data-local-image` restoration.
- [x] 1.3 Refactor `frontend/src/features/problems/markdown.ts` (`renderProblemMarkdown`) to share `markdownMath.ts` while preserving `/api/uploads/problem/` image rules and `.problem-math-block` display wrapper semantics (including whole-formula zero-SVG fallback and paragraph-interrupting `$$...$$`).
- [x] 1.4 Update `frontend/src/themes/classic/pages/admin/notice/NoticeList.vue` so both create (`admin-notice-create-editor`) and edit (`admin-notice-edit-editor`) `<MdEditor>` instances bind `registerMarkdownPreview(..., renderNoticeMarkdown)` with `onScopeDispose` cleanup and set `no-mermaid no-katex no-highlight`.

## 2. Automated Unit, Component & Browser Verification

- [x] 2.1 Expand `frontend/src/features/portal/markdown.test.ts` to verify:
  - Owner's full contest introduction sample (`$10^9$`, `$3\times 10^7$`, `$n \le 10^5$`, `$O(n^2)$`, `$10^{10}$`, `$2\times10^9$`, `$9\times10^{18}$`, percentages `10%`/`60%`, `'\n'`) renders all 7 formulas as KaTeX HTML with positioning styles preserved and prose intact.
  - Zero-SVG whole-formula fallback: inline `$\sqrt{x}$`, block `$$\sqrt{x}$$`, and compound `$\sqrt{x^2 + 1} + 2$` degrade faithfully to escaped original expressions with delimiters, emitting zero `<svg>`/`<math>` and NEVER silently rendering bare `x` or `x^2 + 1 + 2`.
  - Paragraph-adjacent & multi-line display blocks: `前文\n$$a+b$$\n后文` (no blank lines), consecutive blocks `$$a$$\n$$b$$`, multi-line `$$\na + b\n$$`, unclosed `$$` (no paragraph corruption and no inline match on second `$`), and fenced code blocks containing `$10^9$` and `$$a+b$$`; assert exact block count, intact preceding/following prose, and preserved literal code.
  - Escaped `\$10^9$`, inline code `` `$10^9$` ``, currency `$5 and $10`, invalid LaTeX fallback, and staged `blob:` image coexistence across `renderContestMarkdown`, `renderNoticeMarkdown`, `renderClarificationMarkdown`, and `renderIssueMarkdown`.
  - Security regressions: raw `<script>`, `<p style="position:fixed">`, fake `<span data-math-slot="0"></span>`, `\href{javascript:alert(1)}{x}`, `\htmlStyle{position:fixed}{x}`, `\rule{999999em}{999999em}`, and recursive `\def` DoS attempts are all neutralized with zero `svg`/`math`/`script`/outer-`style` tags or attributes surviving.
  - Note: Added Vitest-only `frontend/src/test/setupHappyDom.ts` (registered in `frontend/vite.config.ts`) to patch `happy-dom@16.8.1`'s spec-divergent `Node.prototype.nodeName` getter (which returned `""` and broke `DOMPurify@3.5.1` in Vitest while real browsers are unaffected), ensuring real DOMPurify sanitization executes faithfully in unit/component tests without touching production runtime code.
- [x] 2.2 Expand `frontend/src/features/problems/markdown.test.ts` to verify parity on zero-SVG whole-formula fallback (`$\sqrt{x}$`, `$$\sqrt{x}$$`, `$\sqrt{x^2 + 1} + 2$`), paragraph-adjacent and multi-line `$$...$$`, escaped dollars, currency, and security guards.
- [x] 2.3 Add real component preview verification for `NoticeList.vue` (`frontend/src/themes/classic/pages/admin/notice/NoticeList.test.ts`) asserting that both create and edit `<MdEditor>` instances carry `no-katex` and distinct registered IDs (`admin-notice-create-editor`, `admin-notice-edit-editor`), invoke `renderNoticeMarkdown` through `markdownPreview` for real preview rendering (math + sanitization), switch between create/edit dialogs cleanly without cross-contamination, and unregister cleanly on unmount.
- [x] 2.4 Run full frontend and OpenSpec verification commands:
  - `cd frontend && pnpm exec vp check`
  - `cd frontend && pnpm exec vp test run src/features/portal/markdown.test.ts src/features/problems/markdown.test.ts src/features/issues/images.test.ts src/themes/classic/pages/admin/notice/NoticeList.test.ts` (plus 9 contest/problem suites, 81/81 passed)
  - `cd frontend && pnpm exec vp build`
  - `make openspec-check` and `git diff --check`
- [x] 2.5 Verify rendered contest introduction with the Owner's exact text and `NoticeList` create/edit preview in headless Chrome (desktop light/dark, zero console/page errors, literal zero external CDN requests across both `/contests/1` and `/admin/notices` create/edit dialogs, KaTeX superscripts visibly rendered).
