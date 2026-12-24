import { computed, onMounted, onScopeDispose, shallowReactive, watch } from 'vue';
import { apiClient, useApiClient, type ApiClient } from '@/api/client';
import { isAuthHandled, unwrap } from '@/api/errors';
import type { components } from '@/api/generated/schema';
import { useAuthSession } from '@/features/auth/injection';
import type { AuthSession } from '@/features/auth/session';
import { getRegistrationPolicy } from '@/features/auth/api';

type FeaturePolicy = components['schemas']['FeaturePolicy'];
type RegistrationPolicy = components['schemas']['RegistrationPolicy'];
export type PolicyStatus = 'open' | 'closed' | 'pending' | 'failed';

interface PolicyState<T> {
  owner: string | null;
  value?: T;
  failed: boolean;
  denied: ReadonlySet<keyof T>;
  request?: Promise<void>;
  generation: number;
}

async function getFeaturePolicy(client: ApiClient) {
  const policy = unwrap<FeaturePolicy>(
    await client.GET('/api/system/feature-policy', { cache: 'no-store' }),
  );
  if (!policy) throw new Error('Missing feature policy');
  return policy;
}

function policyQuery<T>(
  load: (client: ApiClient) => Promise<T>,
  ownerFor: (auth: AuthSession) => string | null,
) {
  const sessions = new WeakMap<AuthSession, PolicyState<T>>();
  function forSession(auth: AuthSession) {
    const existing = sessions.get(auth);
    if (existing) return existing;
    const state = shallowReactive<PolicyState<T>>({
      owner: null,
      failed: false,
      denied: new Set(),
      generation: 0,
    });
    sessions.set(auth, state);
    return state;
  }

  function refresh(auth: AuthSession, client: ApiClient, force = false) {
    const state = forSession(auth);
    const owner = ownerFor(auth);
    if (state.owner !== owner) {
      state.owner = owner;
      state.generation++;
      state.failed = false;
      state.value = undefined;
      state.denied = new Set();
      state.request = undefined;
    }
    if (!owner || (state.request && !force)) return state.request;

    const generation = ++state.generation;
    state.request = Promise.resolve().then(async () => {
      const isCurrent = () => state.generation === generation && ownerFor(auth) === owner;
      try {
        const value = await load(client);
        if (!isCurrent()) return;
        state.value = value;
        state.failed = false;
        state.denied = new Set();
      } catch (reason) {
        // Keep confirmed closed flags on a read error, including recent write denials.
        if (isCurrent() && !isAuthHandled(reason)) state.failed = true;
      } finally {
        if (isCurrent()) state.request = undefined;
      }
    });
    return state.request;
  }

  function reject(auth: AuthSession, field: keyof T, client: ApiClient) {
    const state = forSession(auth);
    const owner = ownerFor(auth);
    if (!owner || state.owner !== owner) return;
    state.denied = new Set([...state.denied, field]);
    return refresh(auth, client, true);
  }

  function blockedFor(auth: AuthSession, field: keyof T) {
    return statusFor(auth, field) !== 'open';
  }

  function statusFor(auth: AuthSession, field: keyof T): PolicyStatus {
    const state = forSession(auth);
    const owner = ownerFor(auth);
    if (owner === null || state.owner !== owner) return 'pending';
    if (state.value?.[field] === false || state.denied.has(field)) return 'closed';
    if (state.request) return 'pending';
    if (state.failed) return 'failed';
    if (state.value?.[field] === true) return 'open';
    return 'pending';
  }

  function usePolicy() {
    const client = useApiClient();
    const auth = useAuthSession();
    const state = forSession(auth);
    const owner = computed(() => ownerFor(auth));
    const ownsState = computed(() => owner.value !== null && owner.value === state.owner);
    const retry = () => void refresh(auth, client);
    const onVisibility = () => {
      if (!document.hidden) retry();
    };

    watch(owner, retry, { flush: 'sync' });
    onMounted(() => {
      retry();
      document.addEventListener('visibilitychange', onVisibility);
    });
    onScopeDispose(() => document.removeEventListener('visibilitychange', onVisibility));

    return {
      value: computed(() => (ownsState.value ? state.value : undefined)),
      failed: computed(() => ownsState.value && state.failed),
      pending: computed(() => ownsState.value && !!state.request),
      blocked: (field: keyof T) => ownsState.value && statusFor(auth, field) !== 'open',
      state: (field: keyof T) => computed(() => statusFor(auth, field)),
      retry,
      reject(field: keyof T) {
        if (!ownsState.value) return;
        state.denied = new Set([...state.denied, field]);
        return refresh(auth, client, true);
      },
    };
  }
  return { refresh, reject, blockedFor, statusFor, usePolicy };
}

const registration = policyQuery<RegistrationPolicy>(getRegistrationPolicy, () => 'public');
const features = policyQuery<FeaturePolicy>(getFeaturePolicy, (auth) =>
  auth.state.status === 'authenticated' && auth.state.user ? String(auth.state.user.id) : null,
);

export const useRegistrationPolicy = registration.usePolicy;
export const useFeaturePolicy = features.usePolicy;

export function refreshSavedPolicy(auth: AuthSession, key: string, client: ApiClient = apiClient) {
  if (key === 'auth.policy') return registration.refresh(auth, client, true);
  if (key === 'site.features') return features.refresh(auth, client, true);
}

export function rejectSubmissionPolicy(auth: AuthSession, client: ApiClient = apiClient) {
  return features.reject(auth, 'allow_submission', client);
}

export function submissionPolicyStatus(auth: AuthSession): PolicyStatus {
  return features.statusFor(auth, 'allow_submission');
}

export function isSubmissionBlocked(auth: AuthSession) {
  return submissionPolicyStatus(auth) !== 'open';
}
