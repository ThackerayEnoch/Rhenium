import type { components } from '@/api/generated/schema';
import { safeReturnPath } from '@/features/auth/session';
import { withAppBase } from '@/shared/appBase';

export type SiteBanner = components['schemas']['Banner'];

export function objectValue(value: unknown): Record<string, unknown> | undefined {
  if (value == null || typeof value !== 'object' || Array.isArray(value)) return undefined;
  return value as Record<string, unknown>;
}

function text(value: unknown): string | null {
  return typeof value === 'string' ? value.trim() || null : null;
}

function safeHttpUrl(value: string): string | null {
  if (!/^https?:\/\//.test(value)) return null;
  try {
    const url = new URL(value);
    return url.username || url.password ? null : url.href;
  } catch {
    return null;
  }
}

function urlText(value: unknown): string | null {
  return typeof value === 'string' && value.length > 0 && !/[\\\s\p{Cc}]/u.test(value)
    ? value
    : null;
}

export function safeSiteImage(value: unknown): string | null {
  const source = urlText(value);
  if (!source) return null;
  if (/^\/api\/uploads\/site\/[A-Za-z0-9_-]+\.(?:jpe?g|png|gif|webp)$/i.test(source)) return source;
  return safeHttpUrl(source);
}

export function resolveSiteImageUrl(value: unknown): string | null {
  const source = safeSiteImage(value);
  return source ? withAppBase(source) : null;
}

export function safeSiteLink(value: unknown): string | null {
  const target = urlText(value);
  if (!target) return null;
  if (!target.startsWith('/')) return safeHttpUrl(target);
  const path = safeReturnPath(target);
  return path && !path.startsWith('//') ? path : null;
}

export type FooterSegment =
  | { kind: 'text'; text: string }
  | { kind: 'link'; label: string; href: string; external: boolean };

function pushText(segments: FooterSegment[], chunk: string) {
  if (!chunk) return;
  const previous = segments.at(-1);
  if (previous?.kind === 'text') {
    previous.text += chunk;
  } else {
    segments.push({ kind: 'text', text: chunk });
  }
}

export function parseFooterSegments(footer: string): FooterSegment[] {
  const segments: FooterSegment[] = [];
  let index = 0;
  while (index < footer.length) {
    if (footer[index] !== '[') {
      const next = footer.indexOf('[', index);
      const end = next === -1 ? footer.length : next;
      pushText(segments, footer.slice(index, end));
      index = end;
      continue;
    }
    let closeBracket = -1;
    for (let j = index + 1; j < footer.length; j += 1) {
      if (footer[j] === '[') break;
      if (footer[j] === ']') {
        closeBracket = j;
        break;
      }
    }
    if (closeBracket === -1 || footer[closeBracket + 1] !== '(') {
      pushText(segments, '[');
      index += 1;
      continue;
    }
    let depth = 1;
    let closeParen = -1;
    let invalid = false;
    for (let j = closeBracket + 2; j < footer.length; j += 1) {
      const ch = footer[j] ?? '';
      if (ch === '[' || ch === ']' || /[\s\p{Cc}]/u.test(ch)) {
        invalid = true;
        break;
      }
      if (ch === '(') {
        depth += 1;
      } else if (ch === ')') {
        depth -= 1;
        if (depth === 0) {
          closeParen = j;
          break;
        }
      }
    }
    if (invalid || closeParen === -1) {
      pushText(segments, '[');
      index += 1;
      continue;
    }
    const label = footer.slice(index + 1, closeBracket).trim();
    const rawHref = footer.slice(closeBracket + 2, closeParen);
    const href = label && rawHref ? safeSiteLink(rawHref) : null;
    if (label && href) {
      segments.push({ kind: 'link', label, href, external: !href.startsWith('/') });
    } else {
      pushText(segments, footer.slice(index, closeParen + 1));
    }
    index = closeParen + 1;
  }
  return segments;
}

export function readSitePresentation(value: unknown) {
  const keys = objectValue(value);
  const basic = objectValue(keys?.['site.basic']);
  const items: unknown = objectValue(keys?.['home.banners'])?.items;
  const banners: SiteBanner[] = Array.isArray(items)
    ? items.flatMap((item: unknown): SiteBanner[] => {
        const banner = objectValue(item);
        const image = safeSiteImage(banner?.image_url);
        return image
          ? [
              {
                image_url: image,
                title: text(banner?.title),
                link_url: safeSiteLink(banner?.link_url),
              },
            ]
          : [];
      })
    : [];
  return {
    siteName: text(basic?.site_name),
    subtitle: text(basic?.subtitle),
    footer: text(basic?.footer),
    banners,
  };
}
