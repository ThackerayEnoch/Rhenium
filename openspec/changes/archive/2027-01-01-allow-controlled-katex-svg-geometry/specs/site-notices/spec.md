## MODIFIED Requirements

### Requirement: Site notices and admin notice previews render local KaTeX math consistently
Public site notice pages and admin notice create/edit Markdown editor previews MUST both bind `renderNoticeMarkdown` with local bundled KaTeX rendering (including controlled geometric `<svg>`/`<path>`/`<line>` glyphs inside KaTeX slots and faithful fallback for disallowed tags) and zero external CDN requests.

#### Scenario: Public notice view and admin create/edit notice previews render math offline with matching sanitization
- **WHEN** a site notice contains inline `$...$`, block `$$...$$`, `\begin{cases}`, or `$\sqrt{x}$` math, site upload images, and escaped or unsafe raw HTML/SVG
- **THEN** `NoticePage.vue` and both the create and edit `<MdEditor>` previews in `NoticeList.vue` bind `renderNoticeMarkdown` independently (cleaning up cleanly across dialog switches and unmount without cross-contamination), render valid KaTeX math locally including geometric `<svg>`/`<path>`/`<line>` glyphs, keep zero external CDN requests, enforce `/api/uploads/site/` image scoping, and escape/strip unsafe outer HTML, raw `<svg>`, and disallowed attributes
