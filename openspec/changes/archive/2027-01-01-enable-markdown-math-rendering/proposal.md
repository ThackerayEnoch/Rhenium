# Proposal: Enable Safe Local KaTeX Math Rendering Across Site Markdown

## Why

Currently only problem statements (`renderProblemMarkdown` in `frontend/src/features/problems/markdown.ts`) invoke bundled `katex`. Contest descriptions (`IntroComponent.vue`, `ContestForm.vue`), contest announcements (`NotificationComponent.vue`), contest clarifications (`ClarificationWorkspace.vue`), site notices (`NoticePage.vue`), and issue posts/comments (`IssueDetail.vue`, `IssueForm.vue`) all route through `renderSafeMarkdown` (`frontend/src/features/portal/markdown.ts`), which has no math tokenizer and forbids KaTeX layout markup, leaving `$10^9$` and similar OJ formulas as raw text. Additionally, admin notice editing (`NoticeList.vue`) mounts `MdEditor` without `registerMarkdownPreview` or `no-katex`.

## What Changes

- Extract a shared, hardened local KaTeX math tokenization and sanitization module (`frontend/src/shared/markdownMath.ts`) using bundled `katex` (`^0.16.47`) and `katex/dist/katex.min.css` (zero new dependencies, zero external CDN requests; all `MdPreview`/`MdEditor` instances keep `no-katex`).
- Register `math_block` as a paragraph-terminating block rule (`alt: ['paragraph', 'reference', 'blockquote', 'list']`) with a side-effect-free `silent` probe that requires valid closing `$$`, and guard `math_inline` against matching from the second `$` of `$$`.
- Preserve the zero-SVG / zero-MathML policy **without silent semantic corruption**: inspect KaTeX HTML output before sanitization and, whenever a formula depends on forbidden graphic tags (`<svg>`/`<math>`, e.g., `\sqrt{x}` or tall stretchy delimiters), faithfully fall back the entire formula to escaped plain text including its original `$...$` / `$$...$$` delimiters rather than stripping the radical and rendering bare `x`.
- Integrate `markdownMath.ts` into `frontend/src/features/portal/markdown.ts` (`renderSafeMarkdown`) while keeping outer Markdown `DOMPurify` restrictions (`FORBID_ATTR: ['style', ...]`, `FORBID_TAGS: [..., 'svg', 'math', ...]`) unchanged via isolated KaTeX slot injection, and align `frontend/src/features/problems/markdown.ts` (`renderProblemMarkdown`) to reuse the exact same module.
- Bind `renderNoticeMarkdown` with `no-katex` / `no-mermaid` / `no-highlight` on both create and edit `<MdEditor>` instances in `frontend/src/themes/classic/pages/admin/notice/NoticeList.vue`, with component verification that create/edit previews bind independently and do not cross-contaminate across dialog switches or unmount.

## Scope & Out of Scope

- **In Scope**: Frontend-only Markdown + KaTeX rendering, zero-SVG faithful fallback, paragraph-interrupting block math, sanitization hardening, admin notice editor preview binding, and frontend unit/component/browser verification (`frontend/**` edited exclusively by Gemini; zero backend or contract changes).
- **Out of Scope**:
  - Backend APIs, database schema, OpenAPI contracts (`contracts/openapi.json`), or `schema.d.ts`.
  - Enabling `md-editor-v3` built-in CDN KaTeX/Mermaid/Highlight loaders.
  - Allowing `<svg>` or `<math>` tags in DOMPurify (formulas requiring `<svg>`/`<math>` faithfully fall back to original source text with delimiters).

## Capabilities

### Modified Capabilities
- `contest-lifecycle-and-access`
- `contest-rank-and-clarifications`
- `site-notices`
- `issue-tracker`

## Acceptance Criteria

1. Contest introductions, contest edit previews, contest announcements, contest clarifications, site notices (public and admin create/edit previews), issues/comments, and problem statements render pure-HTML inline `$...$` and display `$$...$$` formulas via bundled local KaTeX HTML + CSS, including all 7 Owner formulas (`$10^9$`, `$3\times 10^7$`, `$n \le 10^5$`, `$O(n^2)$`, `$10^{10}$`, `$2\times10^9$`, `$9\times10^{18}$`) while keeping surrounding percentages (`10%`, `60%`) and prose intact.
2. Any formula whose KaTeX HTML output requires forbidden `<svg>` or `<math>` tags (such as `$\sqrt{x}$`, `$$\sqrt{x}$$`, or `$\sqrt{x^2 + 1} + 2$`) degrades faithfully as a whole to escaped plain text preserving its original delimiters (`$\sqrt{x}$`, etc.) — never stripping the graphic tag and displaying a corrupted partial expression (`x`).
3. Display blocks `$$...$$` adjacent to paragraph text without blank lines (`前文\n$$a+b$$\n后文`), consecutive display blocks, and multi-line display blocks render as separate math blocks with intact surrounding prose, while unclosed `$$`, escaped `\$10^9$`, inline code, fenced code blocks, and currency text (`$5 and $10`) stay literal.
4. Untrusted Markdown cannot inject `style`/`aria-*`/`svg`/`math`/`script` outside KaTeX; malicious LaTeX (`\href{javascript:...}`, `\htmlStyle`, `\rule{999999em}{999999em}`, recursive `\def`) is neutralized by `trust: false`, `maxExpand: 1000`, `maxSize: 10`, and strict KaTeX CSS declaration allowlisting.
5. `NoticeList.vue` create and edit `<MdEditor>` previews bind `renderNoticeMarkdown` with `no-katex`, pass real component preview tests across switch/unmount without cross-contamination, and emit zero external CDN requests.
