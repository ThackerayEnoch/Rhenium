import { describe, expect, it } from 'vite-plus/test';
import { renderClarificationMarkdown } from '@/features/contests/markdown';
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

describe('clarification markdown rendering', () => {
  it('allows contest upload images and approved local draft previews while rejecting external or traversal images', () => {
    const html = renderClarificationMarkdown(
      [
        '![saved](/api/uploads/contest/sample.png)',
        '![draft](blob:https://oj.test/draft-1)',
        '![other-scope](/api/uploads/site/other.png)',
        '![remote](https://tracker.test/pixel.png)',
        '![traversal](/api/uploads/contest/../secret.png)',
        '<img src="/api/uploads/contest/raw.png">',
      ].join('\n\n'),
      (src) => src === 'blob:https://oj.test/draft-1',
    );
    expect(html).toContain('src="/api/uploads/contest/sample.png"');
    expect(html).toContain('src="blob:https://oj.test/draft-1"');
    expect(html).not.toContain('src="/api/uploads/site/other.png"');
    expect(html).not.toContain('https://tracker.test/pixel.png');
    expect(html).not.toContain('secret.png');
    expect(html).not.toContain('<img src="/api/uploads/contest/raw.png">');
  });
});
