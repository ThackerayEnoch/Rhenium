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

registerMathRules(markdown);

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
  if (!token) return '';
  const draftIndex = typeof env?.draftIndex === 'function' ? env.draftIndex(src) : undefined;
  if (typeof draftIndex === 'number') {
    token.attrSet('data-local-image', String(draftIndex));
  } else if (typeof env?.allowImage !== 'function' || !env.allowImage(src)) {
    return renderer.renderInline(token.children ?? [], options, env);
  } else {
    token.attrSet('src', withAppBase(src));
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
  return renderSafeMarkdown(
    source,
    (src) =>
      /^\/api\/uploads\/(?:site|contest)\/[A-Za-z0-9._-]+$/.test(src) &&
      src.startsWith(`/api/uploads/${imageScope}/`) &&
      !src.includes('..'),
  );
}

export function renderSafeMarkdown(
  source: string,
  allowImage: (src: string) => boolean,
  localImage?: (src: string) => boolean,
): string {
  const draftUrls: string[] = [];
  const mathSlots: (string | undefined)[] = [];
  const env: MarkdownMathEnv & {
    allowImage: (src: string) => boolean;
    draftIndex?: (src: string) => number | undefined;
  } = {
    allowImage,
    mathSlots,
    draftIndex: localImage
      ? (src: string) =>
          src.startsWith('blob:') && localImage(src) ? draftUrls.push(src) - 1 : undefined
      : undefined,
  };
  const generated = markdown.render(source, env);
  const config = {
    ALLOWED_TAGS: allowedTags,
    ALLOWED_ATTR: ['alt', 'class', 'href', 'rel', 'src', 'target', 'title'],
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
    FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio'],
    FORBID_ATTR: ['style', 'id', 'name', 'onerror', 'onclick'],
  };
  if (!localImage && mathSlots.length === 0) return DOMPurify.sanitize(generated, config);

  const template = document.createElement('template');
  const addTags = mathSlots.length > 0 ? ['span', 'div'] : [];
  const addAttr = [
    ...(localImage ? ['data-local-image'] : []),
    ...(mathSlots.length > 0 ? ['data-math-slot'] : []),
  ];
  const fragment = DOMPurify.sanitize(generated, {
    ...config,
    ...(addTags.length > 0 ? { ADD_TAGS: addTags } : {}),
    ADD_ATTR: addAttr,
    RETURN_DOM_FRAGMENT: true,
  });
  if (!fragment) return '';
  if (localImage) {
    for (const img of fragment.querySelectorAll('img[data-local-image]')) {
      const index = img.getAttribute('data-local-image');
      const src = index === null ? undefined : draftUrls[Number(index)];
      if (src) img.setAttribute('src', src);
      img.removeAttribute('data-local-image');
    }
  }
  if (mathSlots.length > 0) {
    restoreMathSlots(fragment, mathSlots);
  }
  template.content.append(fragment);
  return template.innerHTML;
}
