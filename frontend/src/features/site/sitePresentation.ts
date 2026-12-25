import { computed, onMounted, onScopeDispose, shallowReactive, watch } from 'vue';
import { useApiClient, type ApiClient } from '@/api/client';
import { isAuthHandled, unwrap } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import type { AuthSession, AuthUser } from '@/features/auth/session';
import { readSitePresentation } from './presentation';

export const DEFAULT_SITE_NAME = 'Rhenium';

const fallback = readSitePresentation(undefined);

interface SitePresentationState {
  owner: AuthUser | null;
  value: ReturnType<typeof readSitePresentation>;
  request?: Promise<void>;
  generation: number;
  failed: boolean;
  publicSiteName: string | null;
  publicSubtitle: string | null;
  publicRequest?: Promise<void>;
  publicGeneration: number;
}

function createState() {
  return shallowReactive<SitePresentationState>({
    owner: null,
    value: fallback,
    generation: 0,
    failed: false,
    publicSiteName: null,
    publicSubtitle: null,
    publicGeneration: 0,
  });
}

const sessions = new WeakMap<AuthSession, ReturnType<typeof createState>>();

function getState(auth: AuthSession) {
  const existing = sessions.get(auth);
  if (existing) return existing;
  const state = createState();
  sessions.set(auth, state);
  return state;
}

function currentUser(auth: AuthSession) {
  return auth.state.status === 'authenticated' ? auth.state.user : null;
}

function trimText(value: string | null | undefined): string | null {
  return typeof value === 'string' ? value.trim() || null : null;
}

function refreshPublicSiteInfo(auth: AuthSession, client: ApiClient, force = false) {
  const state = getState(auth);
  if (state.publicRequest && !force) return state.publicRequest;

  const generation = ++state.publicGeneration;
  state.publicRequest = Promise.resolve().then(async () => {
    try {
      const info = unwrap(await client.GET('/api/auth/site-info', { cache: 'no-store' }));
      if (state.publicGeneration === generation) {
        state.publicSiteName = trimText(info?.site_name);
        state.publicSubtitle = trimText(info?.subtitle);
      }
    } catch {
      // Keep fallback/existing public branding if endpoint is temporarily unavailable.
    } finally {
      if (state.publicGeneration === generation) state.publicRequest = undefined;
    }
  });
  return state.publicRequest;
}

export function refreshSitePresentation(auth: AuthSession, client: ApiClient, force = false) {
  const state = getState(auth);
  const owner = currentUser(auth);
  if (owner !== state.owner) {
    state.owner = owner;
    state.value = fallback;
    state.request = undefined;
    state.generation += 1;
    state.failed = false;
  }
  if (!owner) {
    return refreshPublicSiteInfo(auth, client, force);
  }
  if (state.request && !force) return state.request;

  const generation = ++state.generation;
  state.request = Promise.resolve().then(async () => {
    try {
      const value = unwrap(await client.GET('/api/system/config', { cache: 'no-store' }));
      if (state.generation === generation && currentUser(auth) === owner) {
        const parsed = readSitePresentation(value);
        state.value = parsed;
        state.failed = false;
        state.publicSiteName = parsed.siteName;
        state.publicSubtitle = parsed.subtitle;
      }
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (state.generation === generation && currentUser(auth) === owner) {
        state.value = fallback;
        state.failed = true;
      }
    } finally {
      if (state.generation === generation) state.request = undefined;
    }
  });
  return state.request;
}

export function useSitePresentation() {
  const client = useApiClient();
  const auth = useAuthSession();
  const state = getState(auth);
  const refresh = () => void refreshSitePresentation(auth, client);

  watch(() => currentUser(auth), refresh);
  const onVisibility = () => {
    if (!document.hidden) refresh();
  };
  onMounted(() => {
    refresh();
    document.addEventListener('visibilitychange', onVisibility);
  });
  onScopeDispose(() => document.removeEventListener('visibilitychange', onVisibility));

  const belongsToUser = computed(() => state.owner !== null && state.owner === currentUser(auth));
  const presentation = computed(() => {
    if (belongsToUser.value) return state.value;
    if (currentUser(auth) === null) {
      return {
        siteName: state.publicSiteName,
        subtitle: state.publicSubtitle,
        footer: null,
        banners: [],
      };
    }
    return fallback;
  });
  const siteName = computed(() => presentation.value.siteName ?? DEFAULT_SITE_NAME);

  return {
    presentation,
    siteName,
    presentationFailed: computed(() => belongsToUser.value && state.failed),
    presentationPending: computed(() => belongsToUser.value && !!state.request),
    retryPresentation: refresh,
  };
}

export function useSiteName() {
  return useSitePresentation().siteName;
}
