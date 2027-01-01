# Tasks: Allow Controlled Geometric SVG Inside KaTeX Math Slots

> Division of labor: **Frontend only (`frontend/**`), implemented directly by Gemini** (zero backend or contract changes). Do not start implementation until GPT6.3 issues `PLAN_APPROVED` and the Owner explicitly approves this Level 3 security boundary, risks, and verification plan.

## 1. Controlled Geometric SVG Sanitizer Inside KaTeX Slots

- [x] 1.1 Update `frontend/src/shared/markdownMath.ts` while leaving outer Markdown `DOMPurify` rules (`FORBID_TAGS: [..., 'svg', 'math', ...]`, `FORBID_ATTR: ['style', ...]`) untouched:
  - Parse `wrapped` KaTeX HTML via inert `DOMParser` **before** DOMPurify to audit every element tag (`span`, `div`, `svg`, `path`, `line` only), per-tag raw attribute ownership (rejecting any disallowed attribute such as `onload`/`href` BEFORE DOMPurify can strip it), required geometric attributes (`width`/`height` on `<svg>`, non-empty `d` on `<path>`, `x1`/`y1`/`x2`/`y2` on `<line>`), optional geometric attributes (`xmlns === 'http://www.w3.org/2000/svg'`, optional `viewBox`/`preserveAspectRatio`, optional `stroke-width`), and `<svg> -> <path|line>` parent-child nesting (zero nested `<svg>`).
  - Capture an ordered pre-sanitization geometric snapshot (`svg` sequence, `width`/`height`/`viewBox`/`preserveAspectRatio`, and ordered `<path d>` / `<line x1 y1 x2 y2 stroke-width>` children).
  - Configure KaTeX-only DOMPurify with `ALLOWED_TAGS: ['span', 'div', 'svg', 'path', 'line']`, strict geometric/layout `ALLOWED_ATTR`, and explicit `FORBID_TAGS`/`FORBID_ATTR`.
  - After DOMPurify, apply existing declaration-level CSS `style` filtering (`position: relative` only), re-extract the ordered post-sanitization geometric snapshot, and compare pre vs post snapshots strictly; degrade the entire formula to `.math-fallback` escaped plain text with delimiters if ANY pre-check fails or ANY geometric element, parent-child relation, or key attribute is missing, altered, or invalid.
  - Export `sanitizeKatexHtmlFragment` (with an optional sanitizer hook for testing post-DOMPurify attribute loss) so unit tests can directly verify every fallback boundary.

## 2. Automated Unit, Security, Component & Visual Verification

- [x] 2.1 Update `frontend/src/features/portal/markdown.test.ts` and `frontend/src/features/problems/markdown.test.ts` to verify:
  - Primitive-accurate rendering of valid KaTeX SVG formulas with zero `.math-fallback`:
    - Owner's exact `$$GPA = \begin{cases} 5 & S \ge 95 \\ 5 - 0.1(95 - S) & 60 \le S < 95 \\ 0 & 0 \le S < 60 \end{cases}$$` renders as `.katex-display` containing `<svg viewBox>` + `<path d>` (2 SVG brace segments);
    - Inline `$\sqrt{x}$`, compound `$\sqrt{x^2 + 1} + 2$`, `$$\sqrt[3]{\frac{x^2 + 1}{y}}$$`, and `$\underbrace{a+b}_{n}$` render as `.katex` containing `<svg viewBox>` + `<path d>`;
    - `$\cancel{x}$` renders as `.katex` containing `<svg>` + `<line x1 y1 x2 y2 stroke-width>` (explicitly asserting `<line>` coordinates and `stroke-width` without requiring `viewBox` or `<path>`).
  - Raw user-written `<svg onload="alert(1)"><script>alert(1)</script></svg>` outside KaTeX stays escaped as literal text with zero `<svg>` outside `.katex`.
  - Direct defense-in-depth fallback tests on `sanitizeKatexHtmlFragment`:
    - Valid `<svg width="1em" height="1em" viewBox="0 0 100 100"><path d="M0 0 H100"/></svg>` with ONE extra forbidden attribute (`onload="alert(1)"` or `href="javascript:alert(1)"`) MUST return full `.math-fallback` with delimiters (NOT silently strip the attribute and return `<svg>`);
    - `<svg width="1em" height="1em"><path/></svg>` missing required `d`, `<svg width="1em" height="1em"><line x1="0" y1="0"/></svg>` missing `x2`/`y2`, and `<svg><path d="M0 0"/></svg>` missing `width`/`height` MUST return `.math-fallback`;
    - Simulated DOMPurify dropping `d` or `viewBox` while keeping `<svg>`/`<path>` element count unchanged MUST return `.math-fallback` via geometric snapshot mismatch;
    - Disallowed tags (`<foreignObject>`, `<use>`, `<image>`, `<script>`, `<math>`) and invalid `xmlns` / `d` MUST return `.math-fallback`.
  - All existing Owner contest-intro, paragraph-adjacent, unclosed-block, trailing-backslash hard-break, currency, escaped-dollar, and KaTeX DoS tests continue passing.
- [x] 2.2 Update `frontend/src/themes/classic/pages/admin/notice/NoticeList.test.ts` to verify `\begin{cases}` and `\sqrt{x}` render as `.katex` with geometric `<svg>` inside `admin-notice-edit-editor` preview while raw user `<svg>` stays escaped.
- [x] 2.3 Run full frontend and OpenSpec checks:
  - `cd frontend && pnpm exec vp check`
  - `cd frontend && pnpm exec vp test run src/features/portal/markdown.test.ts src/features/problems/markdown.test.ts src/features/issues/images.test.ts src/themes/classic/pages/admin/notice/NoticeList.test.ts`
  - `cd frontend && pnpm exec vp build`
  - `make openspec-check` and `git diff --check`
- [x] 2.4 Verify rendered `$$GPA = \begin{cases} ... \end{cases}$$`, `$\sqrt{x^2 + 1}$`, and `$\cancel{x}$` in headless Chrome (`/contests/1` light/dark and `/admin/notices` preview), asserting crisp curly brace / radical / cancel SVG rendering (`svgCount > 0` inside `.katex`, `0` outside `.katex`), zero horizontal overflow, zero console/runtime errors, and literal zero external CDN requests (`ALL_EXTERNAL_REQUESTS: []`).
