import { expect, it } from 'vite-plus/test';
import { formatDocumentTitle } from './pageTitle';
import {
  parseFooterSegments,
  readSitePresentation,
  safeSiteImage,
  safeSiteLink,
} from './presentation';

it('uses the two public presentation keys and retains safe banners in server order', () => {
  const result = readSitePresentation({
    'site.basic': { site_name: '公开站点', subtitle: '副标题', footer: '页脚' },
    'home.banners': {
      items: [
        { image_url: '/api/uploads/site/a.png', title: '第一张', link_url: '/problems' },
        { image_url: 'data:image/svg+xml,unsafe', title: '不安全图片' },
        {
          image_url: 'https://images.example.test/b.webp',
          title: '第二张',
          link_url: 'javascript:alert(1)',
        },
      ],
    },
    'site.features': { allow_submission: false },
  });

  expect(result).toEqual({
    siteName: '公开站点',
    subtitle: '副标题',
    footer: '页脚',
    banners: [
      { image_url: '/api/uploads/site/a.png', title: '第一张', link_url: '/problems' },
      { image_url: 'https://images.example.test/b.webp', title: '第二张', link_url: null },
    ],
  });
});

it('rejects disguised local escapes and unsafe links', () => {
  expect(safeSiteImage('/api/uploads/site/../avatar/a.png')).toBeNull();
  expect(safeSiteImage('/api/uploads/site/%2e%2e/a.png')).toBeNull();
  expect(safeSiteImage('//images.example.test/a.png')).toBeNull();
  expect(safeSiteLink('/\\danger.test')).toBeNull();
  expect(safeSiteLink('/before/..//danger.test')).toBeNull();
  expect(safeSiteLink('https://user:password@example.test/a')).toBeNull();
  expect(safeSiteLink('/contests/1?source=banner#top')).toBe('/contests/1?source=banner#top');
});

it('returns a static-fallback signal for every missing or malformed public field', () => {
  expect(
    readSitePresentation({ 'site.basic': { site_name: '   ', footer: 12 }, 'home.banners': true }),
  ).toEqual({ siteName: null, subtitle: null, footer: null, banners: [] });
});

it('formats browser document titles with custom site names and default fallback', () => {
  expect(formatDocumentTitle('Home', '济大 OJ')).toBe('济大 OJ 在线评测系统');
  expect(formatDocumentTitle('Login', '济大 OJ')).toBe('登录 - 济大 OJ');
  expect(formatDocumentTitle('AdminDashboard', '济大 OJ')).toBe('管理仪表盘 - 济大 OJ');
  expect(formatDocumentTitle(undefined, '   ')).toBe('Rhenium 在线评测系统');
});

it('parses safe inline Markdown links in footer and keeps unsafe or malformed syntax as text', () => {
  expect(
    parseFooterSegments(
      'Powered by [Rhenium](https://github.com/ThackerayEnoch/Rhenium) | [公告](/notices/1)',
    ),
  ).toEqual([
    { kind: 'text', text: 'Powered by ' },
    {
      kind: 'link',
      label: 'Rhenium',
      href: 'https://github.com/ThackerayEnoch/Rhenium',
      external: true,
    },
    { kind: 'text', text: ' | ' },
    { kind: 'link', label: '公告', href: '/notices/1', external: false },
  ]);

  const unsafe =
    'Bad [xss](javascript:alert(1)) [data](data:text/html,hi) [proto](//evil.test) [blank](https://ok.test) [   ](https://ok.test) <b>raw</b>';
  expect(parseFooterSegments(unsafe)).toEqual([
    {
      kind: 'text',
      text: 'Bad [xss](javascript:alert(1)) [data](data:text/html,hi) [proto](//evil.test) ',
    },
    { kind: 'link', label: 'blank', href: 'https://ok.test/', external: true },
    { kind: 'text', text: ' [   ](https://ok.test) <b>raw</b>' },
  ]);

  // Balanced parentheses in external/internal URLs, adjacent links, bracket rejection, and unclosed syntax
  expect(
    parseFooterSegments(
      '[条目](https://example.test/wiki/ABC_(2026))[文档](/docs/a(b)) [参考](https://example.test/a[b]) [未闭合](https://example.test/a(b)',
    ),
  ).toEqual([
    {
      kind: 'link',
      label: '条目',
      href: 'https://example.test/wiki/ABC_(2026)',
      external: true,
    },
    { kind: 'link', label: '文档', href: '/docs/a(b)', external: false },
    {
      kind: 'text',
      text: ' [参考](https://example.test/a[b]) [未闭合](https://example.test/a(b)',
    },
  ]);
});
