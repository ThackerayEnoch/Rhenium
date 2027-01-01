## ADDED Requirements

### Requirement: Classic contest introductions, edit previews, and announcements render local KaTeX math safely
Classic contest introductions, admin contest description editor previews, and contest announcements MUST render pure-HTML inline `$...$` and display `$$...$$` LaTeX math locally via bundled KaTeX without external CDN requests, faithfully fall back any SVG/MathML-dependent formula to escaped original source with delimiters, and preserve strict outer Markdown sanitization.

#### Scenario: Contest introduction renders OJ complexity formulas and paragraph-adjacent display blocks cleanly
- **WHEN** a contest description or announcement contains inline formulas (`$10^9$`, `$3\times 10^7$`, `$n \le 10^5$`, `$O(n^2)$`, `$10^{10}$`, `$2\times10^9$`, `$9\times10^{18}$`), display blocks adjacent to prose without blank lines (`前文\n$$a+b$$\n后文`), consecutive or multi-line display blocks, percentages (`10%`, `60%`), and C++ prose (`'\n'`)
- **THEN** `renderContestMarkdown` renders all pure-HTML inline formulas and display blocks via bundled KaTeX (`class="katex"`, `class="katex-display"`) with preserved KaTeX positioning styles and separate block structure while leaving surrounding prose, percentages, escaped `\$10^9$`, inline code, fenced code blocks, unclosed `$$`, and currency text (`$5 and $10`) literal

#### Scenario: Formulas requiring forbidden SVG or MathML tags fall back faithfully without losing symbols
- **WHEN** a contest description or announcement contains a formula whose KaTeX HTML output requires `<svg>` or `<math>` (such as `$\sqrt{x}$`, `$$\sqrt{x}$$`, or `$\sqrt{x^2 + 1} + 2$`)
- **THEN** the renderer keeps `<svg>` and `<math>` forbidden and degrades that entire formula to escaped plain text preserving the original expression and delimiters (never stripping `<svg>` to display a corrupted expression like bare `x`)

#### Scenario: Contest Markdown previews remain offline and reject unsafe HTML or style injection
- **WHEN** a contest introduction, announcement, or editor preview contains raw HTML (`<script>`, `<p style="position:fixed">`), fake slot markup (`<span data-math-slot="0"></span>`), unsafe links, or disallowed LaTeX commands (`\href{javascript:alert(1)}{x}`, `\htmlStyle{color:red}{x}`, `\rule{999999em}{999999em}`)
- **THEN** raw HTML is escaped, non-KaTeX Markdown elements never retain `style`/`role`/`aria-*` attributes, KaTeX runs with `trust: false`, `maxExpand: 1000`, and `maxSize: 10`, disallowed CSS declarations are stripped, and `MdPreview`/`MdEditor` keep `no-katex` with zero external CDN requests
