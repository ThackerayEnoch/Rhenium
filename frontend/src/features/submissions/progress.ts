import { useApiClient, type ApiClient } from '@/api/client';
import { onScopeDispose, ref, watch, type Ref } from 'vue';
import { useAuthSession } from '@/features/auth/injection';
import type { AuthSession } from '@/features/auth/session';
import { getSubmissionStatus, type JudgeStatus, type SubmissionStatus } from './api';

export function isJudging(status: JudgeStatus) {
  return status === 5 || status === 6 || status === 7;
}

export function positiveId(value: unknown): number | undefined {
  const raw = Array.isArray(value) ? (value.length === 1 ? value[0] : undefined) : value;
  if (typeof raw === 'number') {
    return Number.isSafeInteger(raw) && raw > 0 ? raw : undefined;
  }
  if (typeof raw !== 'string') return undefined;
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) return undefined;
  const id = Number(trimmed);
  return Number.isSafeInteger(id) && id > 0 ? id : undefined;
}

const reads = new WeakMap<AuthSession, Map<string, Promise<SubmissionStatus>>>();

function readStatus(auth: AuthSession, id: number, client: ApiClient) {
  const requests = reads.get(auth) ?? new Map<string, Promise<SubmissionStatus>>();
  reads.set(auth, requests);
  const key = `${auth.state.user?.id ?? 'guest'}:${id}`;
  const pending = requests.get(key);
  if (pending) return pending;
  const request = getSubmissionStatus(id, client).finally(() => requests.delete(key));
  requests.set(key, request);
  return request;
}

export function useSubmissionPolling(
  ids: Readonly<Ref<readonly number[]>>,
  onStatus: (status: SubmissionStatus) => void,
  delay = 1000,
  onError?: (error: unknown) => void,
) {
  const client = useApiClient();
  const auth = useAuthSession();
  const error = ref(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let version = 0;
  let nextIndex = 0;

  function stop() {
    clearTimeout(timer);
    version += 1;
  }

  async function poll() {
    const id = ids.value[nextIndex % ids.value.length];
    if (id === undefined) return;
    nextIndex += 1;
    const currentVersion = version;
    try {
      const status = await readStatus(auth, id, client);
      if (version !== currentVersion) return;
      onStatus(status);
      if (version === currentVersion && ids.value.length) timer = setTimeout(poll, delay);
    } catch (reason) {
      if (version !== currentVersion) return;
      error.value = true;
      onError?.(reason);
    }
  }

  function start() {
    stop();
    nextIndex = 0;
    error.value = false;
    void poll();
  }

  watch([() => ids.value.join(','), () => auth.state.user?.id], start, {
    immediate: true,
    flush: 'post',
  });
  onScopeDispose(stop);

  return { error, retry: start, stop };
}
