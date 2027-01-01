## ADDED Requirements

### Requirement: Issue descriptions and comments render local KaTeX math safely
Issue tracker descriptions, comments, and editor previews MUST render pure-HTML inline `$...$` and display `$$...$$` LaTeX math locally via the shared hardened KaTeX pipeline, faithfully fall back SVG/MathML-dependent formulas to escaped original source with delimiters, and preserve strict outer-Markdown sanitization on untrusted user content.

#### Scenario: Issue post renders math, preserves SVG-formula meaning via fallback, and neutralizes untrusted markup
- **WHEN** an authenticated user authors an issue or comment containing `$O(n \log n)$`, paragraph-adjacent `$$10^9 + 7$$`, `$\sqrt{x}$`, raw HTML, disallowed images, or untrusted LaTeX commands (`\htmlStyle`, `\href{javascript:...}`)
- **THEN** `renderIssueMarkdown` and staged-image previews render pure-HTML math via sanitized KaTeX HTML, degrade `$\sqrt{x}$` faithfully to escaped original text with delimiters (zero `<svg>`), keep only allowed issue/draft images, escape raw HTML, and block non-KaTeX `style` injection and unsafe LaTeX execution
