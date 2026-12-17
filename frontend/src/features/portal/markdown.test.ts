import { describe, expect, it } from 'vite-plus/test';
import { renderNoticeMarkdown } from './markdown';

describe('notice markdown rendering', () => {
  it('preserves safe markdown text and list structure', () => {
    const html = renderNoticeMarkdown(
      '# Announcement\n\n- first\n- second\n\n![diagram](/api/uploads/site/example.png)',
    );
    expect(html).toContain('Announcement');
    expect(html).toContain('<ul>');
    expect(html).not.toContain('https://');
  });

  it('escapes raw HTML and removes event handlers and unsafe links', () => {
    const html = renderNoticeMarkdown(
      '<script>window.pwned=true</script>\n\n[xss](javascript:alert(1))\n\n![remote](https://tracker.test/pixel.png)',
    );
    expect(html).not.toContain('<script>');
    expect(html).not.toMatch(/<a\b[^>]*href=["']javascript:/i);
    expect(html).not.toContain('https://tracker.test/pixel.png');
    expect(html).toContain('&lt;script&gt;');
  });

  it('adds safe target attributes to external links and rejects traversal images', () => {
    const html = renderNoticeMarkdown(
      '[external](https://example.test)\n\n![bad](/api/uploads/site/../secret.svg)',
    );
    expect(html).toContain('target="_blank"');
    expect(html).toContain('rel="noopener noreferrer"');
    expect(html).not.toContain('src="/api/uploads/site/../secret.svg"');
  });
});
