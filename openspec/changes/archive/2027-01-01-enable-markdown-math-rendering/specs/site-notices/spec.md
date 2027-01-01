## ADDED Requirements

### Requirement: Site notices and admin notice previews render local KaTeX math consistently
Public site notice pages and admin notice create/edit Markdown editor previews MUST both bind `renderNoticeMarkdown` with local bundled KaTeX rendering, faithful whole-formula fallback for SVG/MathML-dependent expressions, and `no-katex` enabled on `MdPreview`/`MdEditor` components.

#### Scenario: Public notice view and admin create/edit notice previews render math offline with matching sanitization
- **WHEN** a site notice contains pure-HTML inline `$...$` or block `$$...$$` math, an SVG-dependent formula such as `$\sqrt{x}$`, site upload images, and escaped or unsafe raw HTML
- **THEN** `NoticePage.vue` and both the create and edit `<MdEditor>` previews in `NoticeList.vue` bind `renderNoticeMarkdown` independently (cleaning up cleanly across dialog switches and unmount without cross-contamination), render pure-HTML math locally, degrade SVG-dependent formulas faithfully with delimiters, keep `no-katex` with zero external CDN requests, enforce `/api/uploads/site/` image scoping, and strip unsafe HTML/attributes
