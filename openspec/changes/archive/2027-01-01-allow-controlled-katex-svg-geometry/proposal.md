# Proposal: Allow Controlled Geometric SVG Inside KaTeX Math Slots

## Why

Item #80 enabled local KaTeX rendering across site Markdown while forbidding all `<svg>` tags and degrading any SVG-containing formula to raw LaTeX text. In real OJ problem statements and contest descriptions, however, common piecewise functions (`$$GPA = \begin{cases} 5 & S \ge 95 \\ 5 - 0.1(95 - S) & 60 \le S < 95 \\ 0 & 0 \le S < 60 \end{cases}$$`), radicals (`\sqrt{x}`), tall extensible delimiters, over/underbraces, and `\cancel{x}` all rely on KaTeX's geometric `<svg><path d="..."/></svg>` or `<svg><line .../></svg>` primitives. Falling back to raw text prevents these core OJ formulas from rendering cleanly.

## What Changes

- Keep outer Markdown (`renderSafeMarkdown`, `renderProblemMarkdown`) strictly **zero-SVG** and **zero-`style`** (`html: false`, `FORBID_TAGS: [..., 'svg', 'math', ...]`, `FORBID_ATTR: ['style', ...]`).
- Inside the isolated KaTeX slot sanitizer (`frontend/src/shared/markdownMath.ts`) ONLY, allow KaTeX's minimal pure-geometry SVG primitives: tags `['span', 'div', 'svg', 'path', 'line']` and safe geometric/layout attributes (`xmlns`, `width`, `height`, `viewBox`, `preserveAspectRatio`, `d`, `x1`, `y1`, `x2`, `y2`, `stroke-width`, plus existing `class`, `aria-hidden`, `aria-label`, `role`, `style`), with post-sanitization attribute value validation (`xmlns === 'http://www.w3.org/2000/svg'`, strict path `d` and numeric/length regexes).
- Retain whole-formula faithful plain-text fallback (`<span|div class="math-fallback">`) whenever KaTeX raw output contains any tag outside `{'span', 'div', 'svg', 'path', 'line'}` (such as `<math>`, `<foreignObject>`, `<use>`, `<image>`, `<script>`, `<animate>`, `<a>`, `<style>`) or fails geometric attribute verification, ensuring mathematical meaning is never silently corrupted.
- Add unit, security, and headless Chrome visual tests verifying Owner's exact `GPA = \begin{cases} ... \end{cases}` piecewise function, `\sqrt{x}`, `\sqrt[3]{\frac{x^2+1}{y}}`, `\cancel{x}`, outer raw-`<svg>` rejection, and zero horizontal page overflow across contest/notice/clarification/issue/problem renderers.

## Scope & Out of Scope

- **In Scope**: Frontend-only KaTeX slot sanitizer update (`frontend/src/shared/markdownMath.ts`), unit/security tests (`portal/markdown.test.ts`, `problems/markdown.test.ts`, `NoticeList.test.ts`), and headless Chrome visual verification (`frontend/**` edited directly by Gemini; zero backend or contract changes).
- **Out of Scope**:
  - Allowing user-authored `<svg>` anywhere outside KaTeX slots in Markdown.
  - Allowing executable/referencing SVG elements (`<script>`, `<foreignObject>`, `<use>`, `<image>`, `<a>`, `<animate>`, `<set>`, `<filter>`, `<feImage>`, `<style>`, `href`, `xlink:href`, `on*`).
  - Allowing `<math>` (MathML) tags or external CDN requests.

## Capabilities

### Modified Capabilities
- `contest-lifecycle-and-access`
- `contest-rank-and-clarifications`
- `site-notices`
- `issue-tracker`

## Acceptance Criteria

1. `$$GPA = \begin{cases} 5 & S \ge 95 \\ 5 - 0.1(95 - S) & 60 \le S < 95 \\ 0 & 0 \le S < 60 \end{cases}$$`, `$\sqrt{x}$`, `$$\sqrt[3]{\frac{x^2+1}{y}}$$`, `$\cancel{x}$`, and `\underbrace{a+b}_{n}` render cleanly as KaTeX HTML with preserved geometric `<svg>`/`<path>`/`<line>` elements across contest intro/announcements/clarifications, site notices (public and admin preview), issues, and problem statements.
2. User-authored raw `<svg>` (e.g., `<svg onload="alert(1)"><script>...</script></svg>`, `<svg><use href="..."></svg>`) outside KaTeX remains escaped as literal text and strictly forbidden by outer DOMPurify (`svg` stays in outer `FORBID_TAGS`).
3. Inside KaTeX slots, only `span`/`div`/`svg`/`path`/`line` with strictly validated geometric attributes and CSS declarations survive; any unexpected tag (`<math>`, `<foreignObject>`, `<use>`, `<image>`, `<script>`, `<animate>`, `<a>`) or invalid geometric attribute triggers whole-formula faithful fallback without emitting partial/corrupted math or dangerous markup.
4. Headless Chrome renders the Owner's `GPA = \begin{cases} ... \end{cases}` formula and `\sqrt{x^2+1}` visibly with crisp tall curly brace and radical bar, zero horizontal overflow, zero runtime/console errors, and literal zero external CDN requests.
