import DOMPurify from 'dompurify';
import katex from 'katex';
import MarkdownIt from 'markdown-it';
import 'katex/dist/katex.min.css';
import { withAppBase } from '@/shared/appBase';

const markdown = new MarkdownIt({
  html: false,
  linkify: false,
  breaks: false,
  typographer: false,
});

markdown.inline.ruler.before('escape', 'problem_math_inline', (state, silent) => {
  const start = state.pos;
  if (state.src[start] !== '$' || state.src[start + 1] === '$') return false;
  const end = state.src.indexOf('$', start + 1);
  if (end <= start + 1 || /\s$/.test(state.src.slice(start + 1, end))) return false;
  if (!silent) {
    const token = state.push('problem_math_inline', 'span', 0);
    token.content = state.src.slice(start + 1, end);
  }
  state.pos = end + 1;
  return true;
});

markdown.block.ruler.before('fence', 'problem_math_block', (state, startLine, _endLine, silent) => {
  const start = (state.bMarks[startLine] ?? 0) + (state.tShift[startLine] ?? 0);
  const line = state.src.slice(start, state.eMarks[startLine] ?? start);
  if (!line.startsWith('$$')) return false;
  const endMarker = state.src.indexOf('$$', start + 2);
  if (endMarker < 0) return false;
  if (!silent) {
    const token = state.push('problem_math_block', 'div', 0);
    token.block = true;
    token.content = state.src.slice(start + 2, endMarker).trim();
  }
  state.line = state.src.slice(0, endMarker + 2).split('\n').length;
  return true;
});

markdown.renderer.rules.problem_math_inline = (tokens, index) =>
  katex.renderToString(tokens[index]?.content ?? '', {
    displayMode: false,
    output: 'html',
    strict: 'ignore',
    throwOnError: false,
  });

markdown.renderer.rules.problem_math_block = (tokens, index) =>
  `<div class="problem-math-block" role="img" aria-label="数学公式">${katex.renderToString(
    tokens[index]?.content ?? '',
    {
      displayMode: true,
      output: 'html',
      strict: 'ignore',
      throwOnError: false,
    },
  )}</div>`;

const defaultLinkOpen = markdown.renderer.rules.link_open;
markdown.renderer.rules.link_open = (tokens, index, options, env, renderer) => {
  const token = tokens[index];
  const rawHref = token?.attrGet('href');
  const href = typeof rawHref === 'string' ? rawHref : '';
  if (
    token &&
    (href.startsWith('https://') || href.startsWith('http://') || href.startsWith('mailto:'))
  ) {
    token.attrSet('target', '_blank');
    token.attrSet('rel', 'noopener noreferrer');
  }
  return defaultLinkOpen
    ? defaultLinkOpen(tokens, index, options, env, renderer)
    : renderer.renderToken(tokens, index, options);
};

const defaultImage = markdown.renderer.rules.image;
markdown.renderer.rules.image = (tokens, index, options, env, renderer) => {
  const token = tokens[index];
  const rawSrc = token?.attrGet('src');
  const src = typeof rawSrc === 'string' ? rawSrc : '';
  if (!token || !/^\/api\/uploads\/problem\/[A-Za-z0-9._-]+$/.test(src) || src.includes('..')) {
    return renderer.renderInline(token?.children ?? [], options, env);
  }
  token.attrSet('src', withAppBase(src));
  return defaultImage
    ? defaultImage(tokens, index, options, env, renderer)
    : renderer.renderToken(tokens, index, options);
};

const allowedTags = [
  'a',
  'blockquote',
  'br',
  'code',
  'del',
  'div',
  'em',
  'h1',
  'h2',
  'h3',
  'h4',
  'hr',
  'img',
  'li',
  'ol',
  'p',
  'pre',
  'span',
  'strong',
  'table',
  'tbody',
  'td',
  'th',
  'thead',
  'tr',
  'ul',
];

export function renderProblemMarkdown(source: string | null | undefined): string {
  if (!source) return '';
  return DOMPurify.sanitize(markdown.render(source), {
    ALLOWED_TAGS: allowedTags,
    ALLOWED_ATTR: [
      'alt',
      'aria-hidden',
      'aria-label',
      'class',
      'href',
      'rel',
      'role',
      'src',
      'style',
      'target',
      'title',
    ],
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
    FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio'],
    FORBID_ATTR: ['id', 'name', 'onerror', 'onclick'],
  });
}
