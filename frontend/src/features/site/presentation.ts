import type { components } from '@/api/generated/schema';
import { safeReturnPath } from '@/features/auth/session';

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

export function safeSiteLink(value: unknown): string | null {
  const target = urlText(value);
  if (!target) return null;
  if (!target.startsWith('/')) return safeHttpUrl(target);
  const path = safeReturnPath(target);
  return path && !path.startsWith('//') ? path : null;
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
