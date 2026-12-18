import DOMPurify from 'dompurify';
import MarkdownIt from 'markdown-it';

const markdown = new MarkdownIt({
  html: false,
  linkify: false,
  breaks: false,
  typographer: false,
});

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
  if (
    !token ||
    !/^\/api\/uploads\/(?:site|contest)\/[A-Za-z0-9._-]+$/.test(src) ||
    !src.startsWith(`/api/uploads/${env?.imageScope}/`) ||
    src.includes('..')
  ) {
    return renderer.renderInline(token?.children ?? [], options, env);
  }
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

export function renderNoticeMarkdown(source: string): string {
  return renderPortalMarkdown(source, 'site');
}

export function renderPortalMarkdown(
  source: string,
  imageScope: 'site' | 'contest' | null,
): string {
  const generated = markdown.render(source, { imageScope });
  return DOMPurify.sanitize(generated, {
    ALLOWED_TAGS: allowedTags,
    ALLOWED_ATTR: ['alt', 'class', 'href', 'rel', 'src', 'target', 'title'],
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
    FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio'],
    FORBID_ATTR: ['style', 'id', 'name', 'onerror', 'onclick'],
  });
}
