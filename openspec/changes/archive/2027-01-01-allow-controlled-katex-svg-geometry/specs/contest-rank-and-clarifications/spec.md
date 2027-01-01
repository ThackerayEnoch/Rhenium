## MODIFIED Requirements

### Requirement: Contest clarifications render local KaTeX math without weakening untrusted Markdown sanitization
Contest clarification messages and compose/reply previews MUST render inline `$...$` and display `$$...$$` LaTeX math (including KaTeX geometric `<svg>`/`<path>`/`<line>` glyphs such as `\begin{cases}` and `\sqrt{x}`) locally via the shared hardened KaTeX pipeline, faithfully fall back any non-geometric/disallowed tag to escaped original source, and preserve strict zero-SVG/zero-`style` sanitization on outer untrusted participant Markdown.

#### Scenario: Participant clarification safely renders math, falls back SVG formulas, and blocks XSS and layout DoS
- **WHEN** a participant or staff clarification message includes inline/block math (including `\begin{cases}` and `$\sqrt{x}$`), a valid contest or staged draft image, raw `<svg onload="alert(1)">`, raw HTML with inline styles, and malicious LaTeX directives (`\href{javascript:alert(1)}{click}`, `\rule{999999em}{999999em}`)
- **THEN** valid KaTeX formulas render with strictly validated geometric `<svg>`/`<path>`/`<line>` glyphs (degrading any disallowed/non-geometric tag cleanly to escaped original text with delimiters), approved contest/draft images remain intact, raw user `<svg>` and HTML are escaped without injecting outer `<svg>` or `style`, and malicious LaTeX directives are neutralized
