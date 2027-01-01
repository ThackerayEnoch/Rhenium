## ADDED Requirements

### Requirement: Contest clarifications render local KaTeX math without weakening untrusted Markdown sanitization
Contest clarification messages and compose/reply previews MUST render pure-HTML inline `$...$` and display `$$...$$` LaTeX math locally via the shared hardened KaTeX pipeline, faithfully fall back SVG/MathML-dependent formulas to escaped original source with delimiters, and preserve strict outer-Markdown sanitization on untrusted participant input.

#### Scenario: Participant clarification safely renders math, falls back SVG formulas, and blocks XSS and layout DoS
- **WHEN** a participant or staff clarification message includes pure-HTML inline/block math (including paragraph-adjacent `$$...$$`), an SVG-dependent formula such as `$\sqrt{x}$`, a valid contest or staged draft image, raw HTML with inline styles, and malicious LaTeX directives (`\href{javascript:alert(1)}{click}`, `\rule{999999em}{999999em}`)
- **THEN** pure-HTML math renders as sanitized KaTeX HTML, `$\sqrt{x}$` falls back intact to escaped original text with delimiters without emitting `<svg>`, approved contest/draft images remain intact, raw HTML is escaped without injecting outer `style`, and malicious LaTeX directives are neutralized
