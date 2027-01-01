import { describe, expect, it } from 'vite-plus/test';
import { renderProblemMarkdown } from './markdown';

function parseHtml(html: string): DocumentFragment {
  const template = document.createElement('template');
  template.innerHTML = html;
  return template.content;
}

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
    const fragment = parseHtml(html);
    expect(html).toContain('katex');
    expect(html).toContain('katex-display');
    expect(fragment.querySelector('.problem-math-block')).not.toBeNull();
    expect(html).not.toContain('<script');
  });

  it('shares zero-SVG whole-formula fallback, paragraph-adjacent display blocks, and currency/escape/XSS guards', () => {
    const radicals = parseHtml(
      renderProblemMarkdown('行内 $\\sqrt{x}$ 与 $\\sqrt{x^2 + 1} + 2$\n\n$$\\sqrt{x}$$'),
    );
    expect(radicals.querySelector('svg, math')).toBeNull();
    expect([...radicals.querySelectorAll('.math-fallback')].map((el) => el.textContent)).toEqual([
      '$\\sqrt{x}$',
      '$\\sqrt{x^2 + 1} + 2$',
      '$$\\sqrt{x}$$',
    ]);

    const adjacent = parseHtml(
      renderProblemMarkdown('前文\n$$10^9 + 7$$\n后文，价格 $5 and $10\n\n转义 \\$10^9$'),
    );
    expect(adjacent.querySelectorAll('.problem-math-block')).toHaveLength(1);
    expect(adjacent.querySelectorAll('.katex-display')).toHaveLength(1);
    expect(adjacent.querySelectorAll('.katex')).toHaveLength(1);
    expect([...adjacent.querySelectorAll('p')].map((p) => p.textContent)).toEqual([
      '前文',
      '后文，价格 $5 and $10',
      '转义 $10^9$',
    ]);

    const malicious = parseHtml(
      renderProblemMarkdown(
        '<p style="position:fixed">bad</p>\n\n$\\href{javascript:alert(1)}{x}$\n\n$\\rule{999999em}{999999em}$',
      ),
    );
    expect(malicious.querySelector('script, svg, math')).toBeNull();
    for (const el of malicious.querySelectorAll('p')) {
      expect(el.hasAttribute('style')).toBe(false);
    }
    expect(malicious.textContent).not.toContain('javascript:');

    // Unclosed $$ must not swallow following prose, fenced code block, or standalone $$a+b$$
    const unclosedBeforeFence = parseHtml(
      renderProblemMarkdown('前文\n$$未闭合\n后文\n```tex\n$$a+b$$\n```\n结尾'),
    );
    expect(unclosedBeforeFence.querySelectorAll('.problem-math-block')).toHaveLength(0);
    expect(unclosedBeforeFence.querySelectorAll('.katex')).toHaveLength(0);
    expect(unclosedBeforeFence.querySelector('pre code')?.textContent).toBe('$$a+b$$\n');
    expect([...unclosedBeforeFence.querySelectorAll('p')].map((p) => p.textContent)).toEqual([
      '前文\n$$未闭合\n后文',
      '结尾',
    ]);

    const unclosedBeforeBlock = parseHtml(
      renderProblemMarkdown('$$没有闭合\n普通正文\n$$a+b$$\n后文'),
    );
    expect(unclosedBeforeBlock.querySelectorAll('.problem-math-block')).toHaveLength(1);
    expect(unclosedBeforeBlock.querySelectorAll('.katex-display')).toHaveLength(1);
    expect([...unclosedBeforeBlock.querySelectorAll('p')].map((p) => p.textContent)).toEqual([
      '$$没有闭合\n普通正文',
      '后文',
    ]);

    // Trailing backslash before newline must preserve hard line break instead of crossing lines into inline math
    const hardBreak = parseHtml(renderProblemMarkdown('前文 $a\\\nb$ 后文'));
    expect(hardBreak.querySelectorAll('.katex')).toHaveLength(0);
    expect(hardBreak.querySelectorAll('br')).toHaveLength(1);
    expect(hardBreak.textContent).toContain('前文 $a');
    expect(hardBreak.textContent).toContain('b$ 后文');

    // Same-line escaped dollar inside math still renders
    expect(
      parseHtml(renderProblemMarkdown('金额 $\\$5$ 元')).querySelectorAll('.katex'),
    ).toHaveLength(1);
  });
});
