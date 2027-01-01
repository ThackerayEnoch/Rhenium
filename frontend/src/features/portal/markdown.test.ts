import { describe, expect, it } from 'vite-plus/test';
import { renderClarificationMarkdown, renderContestMarkdown } from '@/features/contests/markdown';
import { renderIssueMarkdown } from '@/features/issues/images';
import { sanitizeKatexHtmlFragment } from '@/shared/markdownMath';
import { renderNoticeMarkdown } from './markdown';

function parseHtml(html: string): DocumentFragment {
  const template = document.createElement('template');
  template.innerHTML = html;
  return template.content;
}

const ownerContestIntroSample = `比赛简介 奖项设置如下： 一等奖：总人数的10%，二等奖：总人数的20%，三等奖：总人数的30%（前60%有奖）。 排名没在前 60% 但是至少做出 1 题的颁发优胜奖。 另设 冠军奖、最佳女生奖 两个大奖。 禁止作弊，赛后将会进行代码查重。

支持语言：C, C++, Java, Python.

究竟什么程度的时空复杂度才能通过题目？每道题目均有自己独立的时空间限制，标注在题头上。1 秒时间内可接受的基本运算次数（加减乘除等）约为 $10^9$，128MB 空间约可定义总大小不超过 $3\\times 10^7$ 的 int 类型数组（long long 和 double 类型所占空间为 int 的两倍，而 char 类型所占空间为 int 的四分之一）。可以通过题面内的相关数据算出程序大致的运算次数。如果这个数字比可接受的复杂度数字大很多的话，就没有必要多次提交该程序了。例如题面数据范围标识 $n \\le 10^5$，你使用了从 1 到 n 的两重循环，则时间复杂度为 $O(n^2)$，计算可得运算次数约为 $10^{10}$，这显然远超评测机的运算速度，所以尽量不要多次提交该程序。

在 C 与 C++ 语言中，int 类型数据能容纳的最大值约为 $2\\times10^9$, long long 类型数据容纳的最大值约为 $9\\times10^{18}$，做题时如出现某个变量的值可能会超过 int 所能表示的最大值，此时应该选择使用 long long 来储存该变量。

C++ 语言使用 cin 和 cout，可以关闭同步流并使用'\\n'进行换行，不然容易超时。`;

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

describe('shared local KaTeX math rendering and security boundaries', () => {
  it('renders all 7 formulas in the owner contest intro sample as KaTeX HTML while preserving surrounding prose', () => {
    const html = renderContestMarkdown(ownerContestIntroSample);
    const fragment = parseHtml(html);
    const katexNodes = fragment.querySelectorAll('.katex');

    expect(katexNodes).toHaveLength(7);
    // KaTeX superscript positioning styles are preserved inside .katex
    expect(fragment.querySelector('.katex [style*="top:"]')).not.toBeNull();
    // Raw $...$ formulas no longer leak verbatim
    expect(html).not.toContain('$10^9$');
    expect(html).not.toContain('$3\\times 10^7$');
    expect(html).not.toContain('$n \\le 10^5$');
    expect(html).not.toContain('$O(n^2)$');
    expect(html).not.toContain('$10^{10}$');
    expect(html).not.toContain('$2\\times10^9$');
    expect(html).not.toContain('$9\\times10^{18}$');
    // Ordinary prose, percentages, and C++ escape string remain intact
    expect(fragment.textContent).toContain('总人数的10%');
    expect(fragment.textContent).toContain('前60%有奖');
    expect(fragment.textContent).toContain("使用'\\n'进行换行");
    expect(fragment.textContent).toContain('支持语言：C, C++, Java, Python.');
    expect(fragment.querySelector('svg, math, script')).toBeNull();
  });

  it('supports inline/block math across notices, clarifications with staged draft images, and issues', () => {
    const draftUrl = 'blob:https://oj.test/clarification-math';
    const clarificationHtml = renderClarificationMarkdown(
      '复杂度 $O(n \\log n)$\n\n$$\\sum_{i=1}^{n} a_i = \\frac{n(n+1)}{2}$$\n\n![draft](' +
        draftUrl +
        ')',
      (src) => src === draftUrl,
    );
    const clarificationDom = parseHtml(clarificationHtml);
    expect(clarificationDom.querySelectorAll('.katex')).toHaveLength(2);
    expect(clarificationDom.querySelectorAll('.katex-display')).toHaveLength(1);
    expect(clarificationDom.querySelector('img')?.getAttribute('src')).toBe(draftUrl);

    const noticeHtml = renderNoticeMarkdown('上限 $10^9 + 7$\n\n$$a^2 + b^2$$');
    expect(parseHtml(noticeHtml).querySelectorAll('.katex')).toHaveLength(2);
    expect(parseHtml(noticeHtml).querySelectorAll('.katex-display')).toHaveLength(1);

    const issueHtml = renderIssueMarkdown('复杂度 $O(n^2)$\n\n$$2^{31} - 1$$');
    expect(parseHtml(issueHtml).querySelectorAll('.katex')).toHaveLength(2);
    expect(parseHtml(issueHtml).querySelectorAll('.katex-display')).toHaveLength(1);
  });

  it('renders piecewise cases, radicals, underbrace, and cancel using controlled geometric SVG inside KaTeX slots', () => {
    const gpaCases =
      '$$GPA = \\begin{cases} 5 & S \\ge 95 \\\\ 5 - 0.1(95 - S) & 60 \\le S < 95 \\\\ 0 & 0 \\le S < 60 \\end{cases}$$';
    const gpaDom = parseHtml(renderContestMarkdown(gpaCases));
    expect(gpaDom.querySelectorAll('.math-fallback')).toHaveLength(0);
    expect(gpaDom.querySelectorAll('.katex-display')).toHaveLength(1);
    const gpaSvgs = [...gpaDom.querySelectorAll('.katex svg')];
    expect(gpaSvgs).toHaveLength(2);
    for (const svg of gpaSvgs) {
      expect(svg.getAttribute('viewBox')).toBeTruthy();
      expect(svg.querySelector('path')?.getAttribute('d')).toBeTruthy();
    }

    const radicalsDom = parseHtml(
      renderContestMarkdown(
        '行内 $\\sqrt{x}$ 与复合 $\\sqrt{x^2 + 1} + 2$ 与 $\\underbrace{a + b}_{n}$\n\n$$\\sqrt[3]{\\frac{x^2 + 1}{y}}$$',
      ),
    );
    expect(radicalsDom.querySelectorAll('.math-fallback')).toHaveLength(0);
    expect(radicalsDom.querySelectorAll('.katex')).toHaveLength(4);
    const radicalSvgs = [...radicalsDom.querySelectorAll('.katex svg')];
    expect(radicalSvgs.length).toBeGreaterThanOrEqual(4);
    for (const svg of radicalSvgs) {
      expect(svg.getAttribute('viewBox')).toBeTruthy();
      expect(svg.querySelector('path')?.getAttribute('d')).toBeTruthy();
    }

    // \cancel emits a <line>-based SVG without viewBox or <path>
    const cancelDom = parseHtml(renderContestMarkdown('取消线 $\\cancel{x}$'));
    expect(cancelDom.querySelectorAll('.math-fallback')).toHaveLength(0);
    expect(cancelDom.querySelectorAll('.katex')).toHaveLength(1);
    const cancelLine = cancelDom.querySelector('.katex svg line');
    expect(cancelLine).not.toBeNull();
    expect(cancelLine?.getAttribute('x1')).toBeTruthy();
    expect(cancelLine?.getAttribute('y1')).toBeTruthy();
    expect(cancelLine?.getAttribute('x2')).toBeTruthy();
    expect(cancelLine?.getAttribute('y2')).toBeTruthy();
    expect(cancelLine?.getAttribute('stroke-width')).toBeTruthy();
  });

  it('degrades the entire formula to escaped fallback on disallowed SVG attributes/tags, missing required geometry, or post-sanitization drift', () => {
    const validPathSvg =
      '<span class="katex"><svg xmlns="http://www.w3.org/2000/svg" width="1em" height="1em" viewBox="0 0 100 100"><path d="M0 0 H100"/></svg></span>';
    expect(
      parseHtml(sanitizeKatexHtmlFragment(validPathSvg, 'x', false)).querySelector('svg'),
    ).not.toBeNull();

    // Valid SVG with ONE extra forbidden attribute must fall back completely (never silently strip onload/href)
    const withOnload =
      '<span class="katex"><svg xmlns="http://www.w3.org/2000/svg" width="1em" height="1em" viewBox="0 0 100 100" onload="alert(1)"><path d="M0 0 H100"/></svg></span>';
    const onloadDom = parseHtml(sanitizeKatexHtmlFragment(withOnload, '\\sqrt{x}', false));
    expect(onloadDom.querySelector('svg')).toBeNull();
    expect(onloadDom.querySelector('.math-fallback')?.textContent).toBe('$\\sqrt{x}$');

    const withHref =
      '<span class="katex"><svg xmlns="http://www.w3.org/2000/svg" width="1em" height="1em" href="javascript:alert(1)"><path d="M0 0 H100"/></svg></span>';
    expect(
      parseHtml(sanitizeKatexHtmlFragment(withHref, '\\sqrt{x}', false)).querySelector(
        '.math-fallback',
      )?.textContent,
    ).toBe('$\\sqrt{x}$');

    // Missing required geometric attributes (path without d, line without x2/y2, svg without width/height)
    const missingD =
      '<span class="katex"><svg xmlns="http://www.w3.org/2000/svg" width="1em" height="1em"><path/></svg></span>';
    expect(
      parseHtml(sanitizeKatexHtmlFragment(missingD, '\\sqrt{x}', false)).querySelector(
        '.math-fallback',
      )?.textContent,
    ).toBe('$\\sqrt{x}$');

    const missingLineCoords =
      '<span class="katex"><svg xmlns="http://www.w3.org/2000/svg" width="1em" height="1em"><line x1="0" y1="0"/></svg></span>';
    expect(
      parseHtml(sanitizeKatexHtmlFragment(missingLineCoords, '\\cancel{x}', false)).querySelector(
        '.math-fallback',
      )?.textContent,
    ).toBe('$\\cancel{x}$');

    const missingSize =
      '<span class="katex"><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path d="M0 0 H100"/></svg></span>';
    expect(
      parseHtml(sanitizeKatexHtmlFragment(missingSize, '\\sqrt{x}', false)).querySelector(
        '.math-fallback',
      )?.textContent,
    ).toBe('$\\sqrt{x}$');

    // Disallowed non-geometric SVG / MathML tags and bad xmlns/d
    for (const unsafeHtml of [
      '<span class="katex"><svg width="1em" height="1em"><foreignObject><script>alert(1)</script></foreignObject></svg></span>',
      '<span class="katex"><svg width="1em" height="1em"><use href="https://evil.test/x.svg#a"/></svg></span>',
      '<span class="katex"><svg width="1em" height="1em"><image href="https://evil.test/x.png"/></svg></span>',
      '<span class="katex"><svg xmlns="https://evil.test" width="1em" height="1em"><path d="M0 0 H100"/></svg></span>',
      '<span class="katex"><svg width="1em" height="1em"><path d="javascript:alert(1)"/></svg></span>',
      '<span class="katex"><math><mi>x</mi></math></span>',
    ]) {
      const dom = parseHtml(sanitizeKatexHtmlFragment(unsafeHtml, 'a+b', true));
      expect(dom.querySelector('svg, math, foreignObject, use, image, script')).toBeNull();
      expect(dom.querySelector('.math-fallback')?.textContent).toBe('$$a+b$$');
    }

    // Simulated sanitizer stripping d or viewBox while keeping svg/path node count unchanged -> snapshot mismatch fallback
    const stripAttrSanitizer = (attrName: 'd' | 'viewBox') => (html: string) => {
      const doc = new DOMParser().parseFromString(html, 'text/html');
      const target =
        attrName === 'd' ? doc.body.querySelector('path') : doc.body.querySelector('svg');
      target?.removeAttribute(attrName);
      const frag = document.createDocumentFragment();
      while (doc.body.firstChild) frag.append(doc.body.firstChild);
      return frag;
    };
    for (const dropped of ['d', 'viewBox'] as const) {
      const dom = parseHtml(
        sanitizeKatexHtmlFragment(
          validPathSvg,
          '\\sqrt{x}',
          false,
          'markdown-math-block',
          stripAttrSanitizer(dropped),
        ),
      );
      expect(dom.querySelector('svg')).toBeNull();
      expect(dom.querySelector('.math-fallback')?.textContent).toBe('$\\sqrt{x}$');
    }
  });

  it('parses paragraph-adjacent, consecutive, and multi-line display blocks while keeping unclosed $$ and fenced code literal', () => {
    const adjacent = parseHtml(renderContestMarkdown('前文\n$$a+b$$\n后文'));
    expect(adjacent.querySelectorAll('.markdown-math-block')).toHaveLength(1);
    expect(adjacent.querySelectorAll('.katex-display')).toHaveLength(1);
    const paragraphs = [...adjacent.querySelectorAll('p')].map((p) => p.textContent);
    expect(paragraphs).toEqual(['前文', '后文']);

    const consecutive = parseHtml(renderContestMarkdown('$$a$$\n$$b$$'));
    expect(consecutive.querySelectorAll('.markdown-math-block')).toHaveLength(2);
    expect(consecutive.querySelectorAll('.katex-display')).toHaveLength(2);

    const multiline = parseHtml(renderContestMarkdown('前文\n$$\na + b\n$$\n后文'));
    expect(multiline.querySelectorAll('.markdown-math-block')).toHaveLength(1);
    expect(multiline.querySelectorAll('.katex-display')).toHaveLength(1);
    expect([...multiline.querySelectorAll('p')].map((p) => p.textContent)).toEqual([
      '前文',
      '后文',
    ]);

    const unclosed = parseHtml(renderContestMarkdown('前文\n$$a+b\n后文与 $x$'));
    expect(unclosed.querySelectorAll('.markdown-math-block')).toHaveLength(0);
    expect(unclosed.querySelectorAll('.katex')).toHaveLength(1);
    expect(unclosed.textContent).toContain('$$a+b');
    expect(unclosed.textContent).toContain('前文');
    expect(unclosed.textContent).toContain('后文与');

    const fenced = parseHtml(renderContestMarkdown('```cpp\n$10^9$\n$$a+b$$\n```'));
    expect(fenced.querySelectorAll('.katex')).toHaveLength(0);
    expect(fenced.querySelector('pre code')?.textContent).toBe('$10^9$\n$$a+b$$\n');

    // Unclosed $$ followed by prose and a fenced code block containing $$a+b$$ must not swallow prose or fence
    const unclosedBeforeFence = parseHtml(
      renderContestMarkdown('前文\n$$未闭合\n后文\n```tex\n$$a+b$$\n```\n结尾'),
    );
    expect(unclosedBeforeFence.querySelectorAll('.markdown-math-block')).toHaveLength(0);
    expect(unclosedBeforeFence.querySelectorAll('.katex')).toHaveLength(0);
    expect(unclosedBeforeFence.querySelector('pre code')?.textContent).toBe('$$a+b$$\n');
    expect([...unclosedBeforeFence.querySelectorAll('p')].map((p) => p.textContent)).toEqual([
      '前文\n$$未闭合\n后文',
      '结尾',
    ]);

    // Unclosed $$ followed by prose and a standalone $$a+b$$ must only render a+b without swallowing prose
    const unclosedBeforeBlock = parseHtml(
      renderContestMarkdown('$$没有闭合\n普通正文\n$$a+b$$\n后文'),
    );
    expect(unclosedBeforeBlock.querySelectorAll('.markdown-math-block')).toHaveLength(1);
    expect(unclosedBeforeBlock.querySelectorAll('.katex-display')).toHaveLength(1);
    expect([...unclosedBeforeBlock.querySelectorAll('p')].map((p) => p.textContent)).toEqual([
      '$$没有闭合\n普通正文',
      '后文',
    ]);

    // Valid multi-line block closed with expr$$ on closing line still works
    const exprClosedMultiline = parseHtml(renderContestMarkdown('$$\na +\nb$$'));
    expect(exprClosedMultiline.querySelectorAll('.markdown-math-block')).toHaveLength(1);
    expect(exprClosedMultiline.querySelectorAll('.katex-display')).toHaveLength(1);
  });

  it('does not misparse escaped dollars, trailing-backslash hard breaks, inline code, currency text, or invalid LaTeX', () => {
    const html = renderContestMarkdown(
      '转义 \\$10^9$，行内代码 `$10^9$`，价格 $5 and $10，非法 $\\badcommand{x}$',
    );
    const fragment = parseHtml(html);

    expect(fragment.textContent).toContain('转义 $10^9$');
    expect(fragment.querySelector('code')?.textContent).toBe('$10^9$');
    expect(fragment.textContent).toContain('价格 $5 and $10');
    // Only the invalid LaTeX enters KaTeX fallback without throwing
    expect(fragment.querySelectorAll('.katex')).toHaveLength(1);
    expect(fragment.textContent).toContain('\\badcommand');

    // Trailing backslash before newline is a Markdown hard line break, never a cross-line inline math escape
    const hardBreak = parseHtml(renderContestMarkdown('前文 $a\\\nb$ 后文'));
    expect(hardBreak.querySelectorAll('.katex')).toHaveLength(0);
    expect(hardBreak.querySelectorAll('br')).toHaveLength(1);
    expect(hardBreak.textContent).toContain('前文 $a');
    expect(hardBreak.textContent).toContain('b$ 后文');

    // Same-line escaped dollar inside inline math still renders cleanly
    const sameLineEscaped = parseHtml(renderContestMarkdown('金额 $\\$5$ 元'));
    expect(sameLineEscaped.querySelectorAll('.katex')).toHaveLength(1);
  });

  it('blocks XSS, outer style injection, fake data-math-slot markup, and KaTeX DoS directives', () => {
    const malicious = [
      '<script>alert(1)</script>',
      '<svg onload="alert(1)"><script>alert(1)</script></svg>',
      '<p style="position:fixed;inset:0;z-index:9999">overlay</p>',
      '<span data-math-slot="0"></span>',
      '$10^9$',
      '$\\href{javascript:alert(1)}{click}$',
      '$\\htmlStyle{position:fixed;background:url(https://evil.test/x)}{boom}$',
      '$\\rule{999999em}{999999em}$',
      '$\\def\\a{\\a\\a}\\a$',
    ].join('\n\n');

    const html = renderClarificationMarkdown(malicious);
    const fragment = parseHtml(html);

    expect(fragment.querySelector('script, svg, math, iframe, style')).toBeNull();
    expect(fragment.textContent).toContain(
      '<svg onload="alert(1)"><script>alert(1)</script></svg>',
    );
    expect(fragment.querySelector('[data-math-slot]')).toBeNull();
    expect(fragment.querySelector('a')).toBeNull();
    expect(html).not.toContain('javascript:');
    expect(html).not.toContain('evil.test');
    expect(html).not.toContain('999999em');
    for (const el of fragment.querySelectorAll('[style]')) {
      expect(el.getAttribute('style') ?? '').not.toMatch(
        /fixed|sticky|z-index|url\(|expression\(|999999/i,
      );
    }

    // No non-KaTeX element may carry style, role, or aria-* attributes
    for (const el of fragment.querySelectorAll('*')) {
      if (el.closest('.katex, .katex-error') || el.classList.contains('markdown-math-block')) {
        continue;
      }
      expect(el.hasAttribute('style')).toBe(false);
      expect(el.hasAttribute('role')).toBe(false);
      expect(el.hasAttribute('aria-hidden')).toBe(false);
      expect(el.hasAttribute('aria-label')).toBe(false);
    }

    // Raw fake slot HTML was escaped as literal text, while legitimate $10^9$ still rendered
    expect(fragment.textContent).toContain('<span data-math-slot="0"></span>');
    expect(fragment.querySelectorAll('.katex').length).toBeGreaterThanOrEqual(1);
  });
});
