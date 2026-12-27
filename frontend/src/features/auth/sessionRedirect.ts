import type { Router } from 'vue-router';
import { APP_BASE_PREFIX, normalizeAppBasePrefix } from '@/shared/appBase';

export type ExternalRedirect = (target: string) => void;

const defaultExternalRedirect: ExternalRedirect = (target) => {
  window.location.assign(target);
};

let externalRedirect: ExternalRedirect = defaultExternalRedirect;

/**
 * Whether the router is mounted under a non-root subpath (such as `/app`).
 * Only subpath deployments redirect expired legacy-system sessions to the domain root `/`;
 * root mounts (`/`) stay on the SPA `/login` page to avoid reloading back into the SPA.
 */
export function isSubpathMount(router?: Router): boolean {
  const base = router ? normalizeAppBasePrefix(router.options.history.base) : APP_BASE_PREFIX;
  return base !== '';
}

export function redirectLegacySessionToSiteRoot(router?: Router): boolean {
  if (!isSubpathMount(router)) return false;
  externalRedirect('/');
  return true;
}

/** Test helper for observing full-page redirects without mutating browser location. */
export function setExternalRedirectForTest(handler?: ExternalRedirect): void {
  externalRedirect = handler ?? defaultExternalRedirect;
}
