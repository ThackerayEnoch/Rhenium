# Design: Controlled Geometric SVG Allowlist Inside Isolated KaTeX Slots

## Context & Ownership

- **Layer**: Frontend only (`frontend/**`), owned and implemented directly by Gemini. Zero backend, database, or OpenAPI contract changes.
- **Root Cause**:
  - In KaTeX 0.16.47 HTML output mode (`output: 'html'`), extensible symbols emit minimal pure-geometry inline SVG:
    - `\begin{cases}` (tall curly brace, e.g., Owner's GPA formula), `\sqrt{...}`, `\underbrace`/`\overbrace`, `\overrightarrow`/`\xrightarrow`, `\widehat`/`\widetilde`: `<svg xmlns="http://www.w3.org/2000/svg" width="..." height="..." viewBox="..." preserveAspectRatio="..."><path d="..."/></svg>`.
    - `\cancel`/`\bcancel`/`\xcancel`: `<svg xmlns="http://www.w3.org/2000/svg" width="..." height="..."><line x1="..." y1="..." x2="..." y2="..." stroke-width="..."/></svg>` (no `viewBox` and no `<path>`).
  - Item #80's `forbiddenMathGraphicTagPattern = /<(?:svg|math)\b/i` rejected all `<svg>`, degrading `\begin{cases}` piecewise formulas to `.math-fallback` plain text.
- **Security Sensitivity (Level 3 Justification)**:
  - `renderSafeMarkdown` renders untrusted user-authored content (contest clarifications and issue tracker posts/comments).
  - Allowing arbitrary `<svg>` introduces XSS vectors (`<script>`, `<foreignObject>`, `<use href>`, `<image href>`, `<animate>`, `onload`/`onerror`).
  - We must keep outer Markdown strictly zero-SVG while enforcing whole-formula fallback inside KaTeX slots whenever any disallowed tag, disallowed attribute, missing required geometric attribute, or post-sanitization geometric drift occurs.

## Decisions

### 1. Outer Markdown Zero-SVG Invariant Unchanged

- `frontend/src/features/portal/markdown.ts` (`renderSafeMarkdown`) and `frontend/src/features/problems/markdown.ts` (`renderProblemMarkdown`) do **not** modify their outer `DOMPurify` configuration:
  - `MarkdownIt({ html: false })` escapes all raw user HTML/SVG before DOMPurify.
  - Outer `DOMPurify` retains `FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio']` and `FORBID_ATTR: ['style', 'id', 'name', 'onerror', 'onclick']`.
- Geometric SVG elements can **only** enter the final HTML through `restoreMathSlots` from the isolated KaTeX slot pass.

### 2. Inert Pre-Sanitization Structural Check, Geometric Snapshot & Post-DOMPurify Diff (`frontend/src/shared/markdownMath.ts`)

1. **Hardened KaTeX Execution**:
   - KaTeX runs with `output: 'html'`, `strict: 'ignore'`, `throwOnError: false`, `trust: false`, `maxExpand: 1000`, `maxSize: 10`.
2. **Pre-Sanitization Inert DOM Audit & Geometric Snapshot (Before DOMPurify)**:
   - Parse `wrapped` HTML inside an **inert** detached document (`new DOMParser().parseFromString(wrapped, 'text/html')`, which never executes scripts or event handlers).
   - Walk every element in `doc.body` **before** DOMPurify runs:
     - **Tag gate**: every element tag name (lowercased) MUST be in `{'span', 'div', 'svg', 'path', 'line'}`. Any other tag (`<math>`, `<foreignObject>`, `<use>`, `<image>`, `<script>`, `<style>`, `<animate>`, `<set>`, `<a>`, `<filter>`, `<feImage>`, etc.) immediately triggers whole-formula `.math-fallback`.
     - **Raw attribute ownership & value gate (pre-DOMPurify)**:
       - On `span` / `div`: every attribute name (lowercased) MUST be in `{'class', 'aria-hidden', 'aria-label', 'role', 'style'}` (plus `title` permitted ONLY on `span.katex-error` emitted by KaTeX's `throwOnError: false`, which DOMPurify still strips cleanly). Any forbidden attribute (`on*`, `id`, `name`, `href`, `xlink:href`, `data-*`, etc.) immediately triggers whole-formula `.math-fallback`.
       - On `svg`: every raw attribute name MUST be in `{'xmlns', 'width', 'height', 'viewBox', 'preserveAspectRatio', 'style', 'class', 'aria-hidden'}` (so an extra forbidden attribute such as `onload`, `onerror`, `href`, `xlink:href`, `id`, `data-*` on an otherwise valid `<svg>` is caught **before** DOMPurify strips it and triggers whole-formula `.math-fallback`!).
         - Required attributes: `width` and `height` MUST both be present and match `/^(?:0|\d+(?:\.\d+)?(?:em|ex|px|rem|%|pt|cm|mm))$/i`.
         - Optional attributes: `xmlns` (when present, MUST equal `'http://www.w3.org/2000/svg'`); `viewBox` (NOT required so `\cancel` `<line>` SVGs work; when present, MUST match `/^-?\d+(?:\.\d+)?(?:\s+-?\d+(?:\.\d+)?){3}$/`); `preserveAspectRatio` (when present, MUST match `/^(?:none|x(?:Min|Mid|Max)Y(?:Min|Mid|Max)(?:\s+(?:meet|slice))?)$/`).
         - Parent/child invariant: `<svg>` MUST NOT be nested inside another `<svg>`, MUST have at least 1 child element, and EVERY direct child MUST be `<path>` or `<line>` (zero unexpected text/element children).
       - On `path`: MUST be a direct child of `<svg>`, MUST have zero child elements, every raw attribute MUST be in `{'d', 'style', 'class'}`, and **required** `d` MUST be non-empty and match `/^[MmLlHhVvCcSsQqTtAaZz0-9.,+\-\s]+$/` (a `<path>` missing `d` or having invalid `d` triggers whole-formula `.math-fallback`).
       - On `line`: MUST be a direct child of `<svg>`, MUST have zero child elements, every raw attribute MUST be in `{'x1', 'y1', 'x2', 'y2', 'stroke-width', 'style', 'class'}`, **required** `x1`, `y1`, `x2`, `y2` MUST all be present and match `/^(?:0|-?\d+(?:\.\d+)?(?:em|ex|px|rem|%|pt|cm|mm)?)$/i`, and optional `stroke-width` (when present) MUST match the same safe length regex.
   - Capture an **ordered geometric snapshot** `preGeometry` from the validated pre-sanitization DOM:
     - Ordered array of every `<svg>` in document order: `{ width, height, viewBox, preserveAspectRatio, children }` where each child in order is `{ tag: 'path', d }` or `{ tag: 'line', x1, y1, x2, y2, strokeWidth }`.
3. **KaTeX-Only DOMPurify Pass**:
   - Run `DOMPurify.sanitize(wrapped, katexSanitizeConfig)` with:
     - `ALLOWED_TAGS: ['span', 'div', 'svg', 'path', 'line']`
     - `ALLOWED_ATTR: ['class', 'aria-hidden', 'aria-label', 'role', 'style', 'xmlns', 'width', 'height', 'viewBox', 'preserveAspectRatio', 'd', 'x1', 'y1', 'x2', 'y2', 'stroke-width']`
     - `ALLOW_DATA_ATTR: false`, `ALLOW_ARIA_ATTR: false`
     - `FORBID_TAGS: ['form', 'input', 'style', 'math', 'iframe', 'video', 'audio', 'script', 'foreignObject', 'use', 'image', 'a', 'animate', 'set', 'filter', 'feImage', 'object', 'embed']`
     - `FORBID_ATTR: ['id', 'name', 'onerror', 'onclick', 'onload', 'href', 'xlink:href']`
     - `RETURN_DOM_FRAGMENT: true`
4. **Post-DOMPurify CSS Filtering & Strict Geometric Snapshot Comparison**:
   - Keep existing declaration-level CSS `style` filtering (`sanitizeKatexStyleAttribute`: `position: relative` only, zero `url()`/`fixed`/`sticky`/`z-index`/`var()`/`calc()`/`expression()`) on all `[style]` elements in the sanitized fragment.
   - Re-extract the **ordered geometric snapshot** `postGeometry` from the sanitized DOMPurify fragment using the exact same extractor (validating tag set, `<svg> -> <path|line>` parent-child nesting, and required/optional geometric attributes).
   - Compare `postGeometry` against `preGeometry` strictly in order:
     - Same number of `<svg>` elements;
     - Matching `width`, `height`, `viewBox`, and `preserveAspectRatio` on each `<svg>`;
     - Same ordered child list (`path` with identical `d`, or `line` with identical `x1`, `y1`, `x2`, `y2`, `strokeWidth`).
   - If `postGeometry` is invalid or differs in ANY way from `preGeometry` (e.g., DOMPurify dropped an element, altered nesting, or stripped/mutated `viewBox`, `d`, `x1`..`y2`, or `stroke-width` while keeping node count identical), discard the fragment and return the faithful whole-formula `.math-fallback`!

### 3. Testable Sanitizer Seam (`sanitizeKatexHtmlFragment`)

- Export `sanitizeKatexHtmlFragment(rawHtml: string, rawExpr: string, displayMode: boolean, blockClassName?: string, customSanitizer?: ...)` (or allow passing an optional sanitizer function for testing post-DOMPurify key-attribute loss while preserving element count) so unit tests can directly verify:
  1. Valid `<svg><path d="..."/></svg>` with ONE extra forbidden attribute (e.g. `onload="alert(1)"`) triggers whole-formula `.math-fallback` (does NOT silently strip `onload` and keep `<svg>`);
  2. `<path/>` missing required `d` or `<line>` missing `x2`/`y2` triggers `.math-fallback`;
  3. Simulated DOMPurify stripping `d` or `viewBox` while keeping `<svg>`/`<path>` node count unchanged triggers `.math-fallback` via snapshot mismatch;
  4. Non-geometric tags (`<foreignObject>`, `<use>`, `<image>`, `<script>`, `<math>`) and invalid `xmlns` trigger `.math-fallback`.

## Risks & Mitigations

| Risk | Mitigation |
| --- | --- |
| DOMPurify strips `onload` / `href` from `<svg>` and lets post-check miss the violation | Inert pre-sanitization DOM audit validates every raw attribute BEFORE DOMPurify and immediately degrades to `.math-fallback`. |
| `<path>` loses `d` or `<svg>` loses `viewBox` during sanitization while node count stays identical | Required geometric attributes are enforced pre-sanitization AND exact ordered geometric snapshots (parent-child structure + `width`/`height`/`viewBox`/`preserveAspectRatio`/`d`/`x1`..`y2`/`stroke-width`) are compared pre- vs post-DOMPurify. |
| `\cancel{x}` `<line>` SVG has no `viewBox` or `<path>` | `viewBox` is optional (validated when present) and `<svg>` accepts ordered `<path>` and/or `<line>` children with primitive-specific validation and test assertions. |
| User writes raw `<svg>` directly in Markdown (clarifications/issues) | `MarkdownIt({ html: false })` escapes raw `<svg>` to literal text AND outer DOMPurify keeps `'svg'` in `FORBID_TAGS`. |
| Wide SVG radical (`width="400em"`) causes horizontal page overflow | KaTeX's bundled `katex.min.css` clips `.hide-tail` with `overflow: hidden`; verified explicitly with `overflow: false` in headless Chrome. |

## Rollback Plan

- Pure frontend change confined to `frontend/src/shared/markdownMath.ts` and tests; rollback is a single frontend revert with zero backend/schema/contract impact.
