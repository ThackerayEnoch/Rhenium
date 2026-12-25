## MODIFIED Requirements

### Requirement: Classic edits and applies site presentation
Authorized editors SHALL edit site title, subtitle, and footer (up to 512 characters, supporting safe inline Markdown `[text](url)` links with live preview and zero `v-html`) and manage Banners via PrimeVue `FileUpload`. Public `site_name` SHALL synchronize across pages and `document.title`, and the home page SHALL render Banners via PrimeVue `Carousel` with navigation arrows disabled (`showNavigators = false`).

#### Scenario: An editor uploads a Banner and saves its reference
- **WHEN** an editor selects a valid site image via PrimeVue `FileUpload`, adds its URL to the unsaved list and saves the edited list
- **THEN** the new item appears only after configuration save, and it appears in the selected position
- **AND** Classic renders the Banner list via PrimeVue `Carousel` with zero previous/next navigator buttons (`showNavigators = false`), indicator dots when multiple valid banners exist, safe image and link targets, and fallback to the default welcome image if all images fail

#### Scenario: Footer renders safe inline Markdown links without raw HTML execution
- **WHEN** an editor saves `site.basic.footer` containing `Powered by [Rhenium](https://github.com/ThackerayEnoch/Rhenium)` or an unsafe link such as `[bad](javascript:alert(1))`
- **THEN** `SettingsBasics.vue` displays a live preview and `HomePage.vue` renders `Powered by ` as text and `Rhenium` as an `<a>` link with `rel="noopener noreferrer"` and `target="_blank"` (internal `/...` paths render as router links)
- **AND** unsafe schemes (`javascript:`, `data:`, protocol-relative `//`) or raw HTML tags are never executed or rendered via `v-html`, remaining safe literal text

#### Scenario: Presentation configuration is empty or unavailable
- **WHEN** site metadata is unavailable or the valid Banner list is empty
- **THEN** the affected regions use the existing site identity, footer or welcome image as applicable
