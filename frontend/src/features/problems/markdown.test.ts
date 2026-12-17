import { describe, expect, it } from 'vite-plus/test';
import { renderProblemMarkdown } from './markdown';

describe('problem markdown rendering', () => {
  it('keeps safe local problem images and strips unsafe markup', () => {
    const html = renderProblemMarkdown(
      '# Title\n\n![ok](/api/uploads/problem/a.png)\n\n![bad](https://evil.test/a.png)\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1))',
    );
    expect(html).toContain('/api/uploads/problem/a.png');
    expect(html).not.toContain('evil.test');
    expect(html).not.toContain('<script');
    expect(html).toContain('[x](javascript:alert(1))');
  });

  it('renders math delimiters as escaped, non-executable content', () => {
    const html = renderProblemMarkdown('Inline $x < y$\n\n$$a^2 + b^2$$');
    expect(html).toContain('katex');
    expect(html).toContain('katex-display');
    expect(html).not.toContain('<script');
  });
});
