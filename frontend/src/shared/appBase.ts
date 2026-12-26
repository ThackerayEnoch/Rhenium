/**
 * Normalize a Vite base URL (such as '/', '/app', '/app/') into a canonical
 * prefix without a trailing slash ('' for root, '/app' for a subpath).
 */
export function normalizeAppBasePrefix(baseUrl: string | undefined): string {
  if (!baseUrl) return '';
  const trimmed = baseUrl.trim();
  if (!trimmed || trimmed === '/' || trimmed === './') return '';
  const withLeadingSlash = trimmed.startsWith('/') ? trimmed : `/${trimmed}`;
  return withLeadingSlash.replace(/\/+$/, '');
}

/**
 * Normalize a Vite base URL into the canonical trailing-slash form ('/' or '/app/').
 */
export function normalizeAppBaseUrl(baseUrl: string | undefined): string {
  const prefix = normalizeAppBasePrefix(baseUrl);
  return prefix ? `${prefix}/` : '/';
}

export const APP_BASE_PREFIX = normalizeAppBasePrefix(import.meta.env.BASE_URL);
export const APP_BASE_URL = normalizeAppBaseUrl(import.meta.env.BASE_URL);

/**
 * Prefix a site-root-relative path (such as '/api/uploads/...' or '/health')
 * with the configured app mount prefix for browser requests and <img> src rendering.
 * External URLs (https://...), protocol-relative URLs, and already-prefixed paths are left unchanged.
 */
export function withAppBase(path: string, basePrefix = APP_BASE_PREFIX): string {
  if (!basePrefix || !path.startsWith('/') || path.startsWith('//')) return path;
  if (path === basePrefix || path.startsWith(`${basePrefix}/`)) return path;
  return `${basePrefix}${path}`;
}

/**
 * Strip the configured app mount prefix from a URL pathname so API path checks
 * (such as '/api/users/me') stay independent of the mount path.
 */
export function stripAppBase(pathname: string, basePrefix = APP_BASE_PREFIX): string {
  if (!basePrefix) return pathname;
  if (pathname === basePrefix) return '/';
  if (pathname.startsWith(`${basePrefix}/`)) return pathname.slice(basePrefix.length);
  return pathname;
}
