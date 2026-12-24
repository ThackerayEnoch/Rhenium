import { computed, onMounted, onScopeDispose, shallowReactive, watch } from 'vue';
import { useApiClient, type ApiClient } from '@/api/client';
import { isAuthHandled, unwrap } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import type { AuthSession, AuthUser } from '@/features/auth/session';
import { readSitePresentation } from './presentation';

const fallback = readSitePresentation(undefined);

interface SitePresentationState {
  owner: AuthUser | null;
  value: ReturnType<typeof readSitePresentation>;
  request?: Promise<void>;
  generation: number;
  failed: boolean;
}

function createState() {
  return shallowReactive<SitePresentationState>({
    owner: null,
    value: fallback,
    generation: 0,
    failed: false,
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
  if (!owner || (state.request && !force)) return state.request;

  const generation = ++state.generation;
  state.request = Promise.resolve().then(async () => {
    try {
      const value = unwrap(await client.GET('/api/system/config', { cache: 'no-store' }));
      if (state.generation === generation && currentUser(auth) === owner) {
        state.value = readSitePresentation(value);
        state.failed = false;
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
  return {
    presentation: computed(() => (belongsToUser.value ? state.value : fallback)),
    presentationFailed: computed(() => belongsToUser.value && state.failed),
    presentationPending: computed(() => belongsToUser.value && !!state.request),
    retryPresentation: refresh,
  };
}
