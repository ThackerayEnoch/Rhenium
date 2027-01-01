# Design: Safe Local KaTeX Math Rendering Across Site Markdown

## Context & Ownership

- **Layer**: Frontend only (`frontend/**`), owned and implemented directly by Gemini. Zero backend, database, or OpenAPI contract changes.
- **Root Cause**:
  - `frontend/src/features/problems/markdown.ts` imports bundled `katex` and `katex/dist/katex.min.css` and registers inline/block math rules on its `MarkdownIt` instance (and previously stripped `<svg>` via DOMPurify without whole-formula fallback, which could drop radical glyphs on `\sqrt{x}`).
  - `frontend/src/features/portal/markdown.ts` (`renderSafeMarkdown` / `renderPortalMarkdown` / `renderNoticeMarkdown`), which backs `frontend/src/features/contests/markdown.ts` (`renderContestMarkdown`, `renderClarificationMarkdown`) and `frontend/src/features/issues/images.ts` (`renderIssueMarkdown`), has no math tokenizer and forbids `span`/`div`/`style`, leaving `$10^9$` verbatim.
  - `frontend/src/themes/classic/pages/admin/notice/NoticeList.vue` mounts create/edit `<MdEditor>` components without `registerMarkdownPreview` or `no-katex`.
- **Security Sensitivity (Level 3 Justification)**:
  - `renderSafeMarkdown` renders untrusted content authored by ordinary authenticated users (contest clarifications and issue tracker posts/comments).
  - KaTeX HTML output relies on inline `style` attributes on `<span>` elements (e.g., `top: -3.063em`, `height: 0.8141em`, `margin-right: 0.05em`). We must keep outer Markdown strictly free of `style`, `svg`, `math`, and arbitrary `aria-*` while also preventing zero-SVG filtering from silently distorting mathematical meaning.

## Decisions

### 1. Shared Math Tokenizer (`frontend/src/shared/markdownMath.ts`)

Create a single shared helper module imported by both `frontend/src/features/portal/markdown.ts` and `frontend/src/features/problems/markdown.ts`:

1. **Bundle-only CSS**: `import 'katex/dist/katex.min.css';` once in `markdownMath.ts`. All `MdPreview` and `MdEditor` components retain `no-katex` so `md-editor-v3` never requests KaTeX assets from external CDNs.
2. **Inline Math Rule (`math_inline`)**:
   - Registered **after `'escape'`** (`md.inline.ruler.after('escape', 'math_inline', ...)`) so backslash-escaped `\$` is handled by `escape` first and remains literal `$`.
   - Inline code spans starting at `` ` `` are consumed by `backticks` and never enter `math_inline`.
   - Opening delimiter guard: `state.src[start] === '$'`, `state.src[start + 1] !== '$'`, **AND** `(start === 0 || state.src[start - 1] !== '$')` so `math_inline` NEVER starts matching on the second `$` of an unclosed `$$` delimiter.
   - Character immediately after opening `$` MUST NOT be whitespace (`\s`) or newline.
   - Scan within the current line (`pos < state.posMax`, stopping immediately on `\n`); skip `\\.` escaped pairs inside the formula so `\$` inside math does not prematurely terminate it.
   - Closing delimiter: single `$` (not followed by `$`), non-empty body (`end > start + 1`), character immediately before closing `$` MUST NOT be whitespace (`\s`), and character immediately after closing `$` MUST NOT be an ASCII digit (`[0-9]`, avoiding currency false positives such as `$5 and $10`).
3. **Paragraph-Interrupting Block Math Rule (`math_block`)**:
   - Registered **after `'fence'`** with explicit paragraph/container termination:
     `md.block.ruler.after('fence', 'math_block', rule, { alt: ['paragraph', 'reference', 'blockquote', 'list'] })`.
   - Why `alt` is mandatory: without `'paragraph'` in `alt`, `markdown-it` never invokes `math_block` while collecting lines of an active paragraph, causing `前文\n$$a+b$$\n后文` (no blank lines) to stay inside a single `paragraph` token.
   - Indentation guard: reject lines indented by 4+ spaces (`state.sCount[startLine] - state.blkIndent >= 4`, preserving indented code blocks).
   - Opening line must begin with `$$` at `(state.bMarks[startLine] + state.tShift[startLine])`.
   - **Single-line block (`$$expr$$`)**: remainder after opening `$$` (trimmed) ends with `$$` and has non-empty expression before the closing `$$` (checking the closing `$$` is not escaped).
   - **Multi-line block**: scans lines `nextLine = startLine + 1 .. endLine - 1` for a line whose trimmed content ends with `$$` (respecting `state.bMarks[nextLine] + state.tShift[nextLine] .. state.eMarks[nextLine]` and ignoring lines indented past blockquote boundaries); collects non-empty body across those lines.
   - **Side-effect-free `silent` probe**: when `silent === true`, `math_block` MUST execute the exact same closing-delimiter detection first and ONLY return `true` if a valid closing `$$` is found (single-line or multi-line), WITHOUT modifying `state.line` or pushing tokens. If no valid closing `$$` exists before `endLine`, both silent and non-silent modes return `false`, ensuring an unclosed `$$` never terminates a preceding paragraph or swallows trailing document text.
   - When `silent === false` and valid, pushes a single `math_block` token carrying `rawExpr` and advances `state.line = closeLine + 1`.

### 2. Zero-SVG Policy & Whole-Formula Faithful Plain-Text Fallback

- **Supported KaTeX HTML Scope**: Pure-HTML formulas rendered by `katex.renderToString(expr, { displayMode, output: 'html', strict: 'ignore', throwOnError: false, trust: false, maxExpand: 1000, maxSize: 10 })` whose output contains zero `<svg>` and zero `<math>` elements (covering superscripts/subscripts like `$10^9$`, `$10^{10}$`, `$2\times10^9$`, `$9\times10^{18}$`, operators/relations `$3\times 10^7$`, `$n \le 10^5$`, complexity `$O(n^2)$`, fractions `\frac{a}{b}`, summations `\sum_{i=1}^n a_i`, Greek letters, etc.).
- **Zero-SVG / Zero-MathML Security Boundary**: Consistent with existing `renderSafeMarkdown` and `renderProblemMarkdown`, `<svg>` and `<math>` remain strictly forbidden in `DOMPurify` across all Markdown surfaces.
- **No Silent Semantic Corruption (Whole-Formula Fallback)**:
  - KaTeX 0.16.47 emits `<svg><path .../></svg>` for radical signs (`\sqrt{x}`) and certain tall extensible delimiters/overbraces. Simply stripping `<svg>` would silently turn `$\sqrt{x}$` into `x`, changing the mathematical meaning.
  - Therefore, **BEFORE** running `DOMPurify` on the KaTeX output, inspect the raw KaTeX HTML string/DOM for any forbidden graphic tag (`/<(?:svg|math)\b/i.test(rawKatexHtml)`).
  - Whenever `<svg>` or `<math>` is present anywhere in that formula's KaTeX output (including compound expressions like `$\sqrt{x^2 + 1} + 2$`), discard the partial KaTeX HTML for that formula and emit a faithful escaped plain-text fallback containing the **complete original formula and its delimiters** (`<span class="math-fallback">$...$</span>` for inline, `<div class="math-fallback">$$...$$</div>` for block, with all HTML special characters escaped via `md.utils.escapeHtml`).
  - Because the fallback carries zero `style`, zero `<svg>`, zero `<math>`, and fully escaped text, it is both 100% safe and 100% mathematically truthful (never dropping a radical or operator).
  - This exact behavior applies identically to both `renderSafeMarkdown` (contests, notices, clarifications, issues) and `renderProblemMarkdown` (problem statements).

### 3. Two-Pass Isolated Sanitization (Outer Strict Policy + Strict KaTeX Slot Injection)

- For formulas that pass the pre-sanitization `<svg>`/`<math>` check:
  1. Run a dedicated KaTeX-only `DOMPurify.sanitize` pass with `ALLOWED_TAGS: ['span', 'div']`, `ALLOWED_ATTR: ['class', 'aria-hidden', 'aria-label', 'role', 'style']`, `ALLOW_DATA_ATTR: false`, `ALLOW_ARIA_ATTR: false`, `FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio']`, `FORBID_ATTR: ['id', 'name', 'onerror', 'onclick']`, `RETURN_DOM_FRAGMENT: true`.
  2. Walk every element in the sanitized KaTeX fragment and filter `style` declaration-by-declaration against an explicit KaTeX CSS property allowlist (`height`, `width`, `min-width`, `top`, `bottom`, `left`, `right`, `margin-top`, `margin-right`, `margin-bottom`, `margin-left`, `padding-top`, `padding-right`, `padding-bottom`, `padding-left`, `vertical-align`, `border-bottom-width`, `border-top-width`, `color`, `background-color`, `font-size`, `position`):
     - `position` ONLY allows literal `relative` (never `fixed`, `absolute`, `sticky`).
     - All other allowed properties only permit safe scalar/length/color tokens matching strict regexes (explicitly rejecting `url(`, `expression(`, `var(`, `calc(`, `@import`, `\\`, `;`, quotes, and `/*`).
     - Any disallowed property or value is dropped; if no valid declarations remain, `style` is removed.
  3. Store the verified HTML string in a per-render `mathSlots: string[]` array inside `env`, and emit `<span data-math-slot="N"></span>` (inline) or `<div data-math-slot="N"></div>` (block).
- The **outer Markdown pass** keeps `html: false` in `MarkdownIt` (escaping any user-written `<span data-math-slot="0">` into literal text before DOMPurify) and keeps **unchanged outer restrictions** (`FORBID_ATTR: ['style', 'id', 'name', 'onerror', 'onclick']`, `FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio']`, `ALLOW_ARIA_ATTR: false`, `ALLOW_DATA_ATTR: false`), temporarily allowing only `'span'`, `'div'`, and `'data-math-slot'` during fragment restoration (matching the existing `data-local-image` pattern in `portal/markdown.ts:115-129`).
- During restoration, only empty slot elements (`el.childNodes.length === 0`) whose `data-math-slot` index matches `mathSlots[index]` are replaced with the pre-sanitized KaTeX (or fallback) fragment; `data-math-slot` is never left in the returned HTML. Non-KaTeX Markdown elements can **never** carry `style`, `role`, or `aria-*`.

### 4. Admin Notice Editor Preview Parity (`NoticeList.vue`)

- Assign explicit distinct editor IDs (`admin-notice-create-editor` and `admin-notice-edit-editor`) to the two `<MdEditor>` instances in `frontend/src/themes/classic/pages/admin/notice/NoticeList.vue`, bind each via `onScopeDispose(registerMarkdownPreview(..., renderNoticeMarkdown))`, and add `no-mermaid no-katex no-highlight` on both.
- Component tests must mount `NoticeList.vue` (or verify both registered editor preview callbacks through `markdownPreview` registration lifecycle) to verify both dialogs bind `renderNoticeMarkdown` independently, render math/sanitized HTML accurately, and cleanly unregister on unmount without cross-contamination.

### 5. Problem Statement Renderer Alignment (`problems/markdown.ts`)

- Refactor `frontend/src/features/problems/markdown.ts` to reuse `markdownMath.ts` while preserving `/api/uploads/problem/` image rules and `.problem-math-block` display wrapper semantics, inheriting paragraph-terminating `$$...$$`, whole-formula zero-SVG fallback, escaped `$` / currency safety, `trust: false`, `maxSize: 10`, and outer-`style` isolation.

## Risks & Mitigations

| Risk | Mitigation |
| --- | --- |
| Zero-SVG filtering silently drops radical sign (`\sqrt{x}` → `x`) | Pre-sanitization `<svg>`/`<math>` detection degrades the entire formula to escaped plain text preserving original `$...$`/`$$...$$` delimiters. |
| Display `$$...$$` immediately after prose line fails to trigger block rule | Register `math_block` with `{ alt: ['paragraph', 'reference', 'blockquote', 'list'] }`, side-effect-free `silent` probe requiring valid closing `$$`, and `math_inline` guard rejecting the second `$` of `$$`. |
| Untrusted user input in clarifications/issues tries XSS or UI redressing via KaTeX `style` | Two-pass slot isolation keeps `FORBID_ATTR: ['style', ...]` on all outer Markdown; KaTeX runs with `trust: false`, `maxExpand: 1000`, `maxSize: 10`; KaTeX `style` declarations pass a strict property/value allowlist (`position: relative` only). |
| Raw `<span data-math-slot="0"></span>` injected in Markdown | `MarkdownIt({ html: false })` escapes raw HTML tags before DOMPurify; slot replacement matches only empty elements produced by the math renderer. |
| External CDN calls from `md-editor-v3` | All `MdPreview` and `MdEditor` instances (including both dialogs in `NoticeList.vue`) set `no-katex` and use bundled `katex` + `katex/dist/katex.min.css`. |

## Rollback Plan

- Pure frontend change with zero backend/schema/contract modifications; rollback is a single frontend revert/redeploy with no data migration or compatibility impact.
