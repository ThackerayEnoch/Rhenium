## MODIFIED Requirements

### Requirement: Issue descriptions and comments render local KaTeX math safely
Issue tracker descriptions, comments, and editor previews MUST render inline `$...$` and display `$$...$$` LaTeX math (including KaTeX geometric `<svg>`/`<path>`/`<line>` glyphs such as `\begin{cases}` and `\sqrt{x}`) locally via the shared hardened KaTeX pipeline, faithfully fall back any non-geometric/disallowed tag to escaped original source, and preserve strict zero-SVG/zero-`style` outer-Markdown sanitization on untrusted user content.

#### Scenario: Issue post renders math, preserves SVG-formula meaning via fallback, and neutralizes untrusted markup
- **WHEN** an authenticated user authors an issue or comment containing `$O(n \log n)$`, `\begin{cases}`, `$\sqrt{x}$`, raw `<svg onload="alert(1)">`, raw HTML, disallowed images, or untrusted LaTeX commands (`\htmlStyle`, `\href{javascript:...}`)
- **THEN** `renderIssueMarkdown` and staged-image previews render valid KaTeX math with strictly validated geometric `<svg>`/`<path>`/`<line>` glyphs (degrading any disallowed/non-geometric tag cleanly to escaped original text with delimiters), keep only allowed issue/draft images, escape raw user `<svg>` and HTML, and block outer `<svg>`/`style` injection and unsafe LaTeX execution
