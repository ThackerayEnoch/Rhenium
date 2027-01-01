import DOMPurify from 'dompurify';
import MarkdownIt from 'markdown-it';
import { withAppBase } from '@/shared/appBase';
import { registerMathRules, restoreMathSlots, type MarkdownMathEnv } from '@/shared/markdownMath';

const markdown = new MarkdownIt({
  html: false,
  linkify: false,
  breaks: false,
  typographer: false,
});

registerMathRules(markdown, { blockClassName: 'problem-math-block' });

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
  const mathSlots: (string | undefined)[] = [];
  const env: MarkdownMathEnv = { mathSlots };
  const generated = markdown.render(source, env);
  const config = {
    ALLOWED_TAGS: allowedTags,
    ALLOWED_ATTR: ['alt', 'class', 'href', 'rel', 'src', 'target', 'title'],
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
    FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio'],
    FORBID_ATTR: ['style', 'id', 'name', 'onerror', 'onclick'],
  };
  if (mathSlots.length === 0) return DOMPurify.sanitize(generated, config);

  const template = document.createElement('template');
  const fragment = DOMPurify.sanitize(generated, {
    ...config,
    ADD_TAGS: ['span', 'div'],
    ADD_ATTR: ['data-math-slot'],
    RETURN_DOM_FRAGMENT: true,
  });
  if (!fragment) return '';
  restoreMathSlots(fragment, mathSlots);
  template.content.append(fragment);
  return template.innerHTML;
}
