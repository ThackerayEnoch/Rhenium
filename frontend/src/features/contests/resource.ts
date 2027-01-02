import { useNotify } from '@/shared/notify';
import { onScopeDispose, ref, shallowRef, watch, type Ref } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';

export function contestError(reason: unknown) {
  if (!(reason instanceof ApiError)) return '请求失败，请稍后重试。';
  if (reason.status >= 500) return reason.message;
  if (reason.serverMessage) return reason.serverMessage;
  switch (reason.code) {
    case 'CONTEST_NOT_STARTED':
      return '竞赛尚未开始。';
    case 'CONTEST_ENDED':
      return '竞赛已结束。';
    case 'CONTEST_ACCESS_DENIED':
      return '您没有权限访问此竞赛内容。';
    case 'CONTEST_PASSWORD_INVALID':
      return '竞赛口令错误。';
    case 'CONTEST_REGISTER_CLOSED':
      return '该竞赛不接受报名。';
    case 'CLARIFICATION_NOT_FOUND':
      return '答疑会话不存在。';
    default:
      return reason.message;
  }
}

export interface ContestResourceOptions {
  pauseWhenHidden?: boolean;
  foregroundMinGapMs?: number;
}

function isDocumentHidden() {
  return typeof document !== 'undefined' && document.visibilityState === 'hidden';
}

export function useContestResource<T>(
  key: Readonly<Ref<unknown>>,
  load: () => Promise<T> | undefined,
  refreshMs?: number,
  options: ContestResourceOptions = {},
) {
  const auth = useAuthSession();
  const notify = useNotify();
  const data = shallowRef<T>();
  const loading = ref(false);
  const failure = shallowRef<{ status?: number; message: string }>();
  const pauseWhenHidden = options.pauseWhenHidden === true;
  const foregroundMinGapMs = Math.max(0, options.foregroundMinGapMs ?? 0);
  let revision = 0;
  let disposed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastCompletedAt = 0;
  let deferredLoad: { preserve: boolean } | undefined;

  function clearTimer() {
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
  }

  function scheduleRefresh(delayMs: number) {
    clearTimer();
    if (disposed || !refreshMs || failure.value || data.value === undefined) return;
    if (pauseWhenHidden && isDocumentHidden()) return;
    timer = setTimeout(() => void reload(true), Math.max(0, delayMs));
  }

  async function reload(preserve = true) {
    if (disposed) return;
    clearTimer();
    if (pauseWhenHidden && isDocumentHidden()) {
      if (!preserve) {
        revision += 1;
        data.value = undefined;
        failure.value = undefined;
        loading.value = false;
        lastCompletedAt = 0;
      }
      deferredLoad = { preserve: deferredLoad ? deferredLoad.preserve && preserve : preserve };
      return;
    }
    deferredLoad = undefined;
    const request = ++revision;
    if (!preserve) {
      data.value = undefined;
      lastCompletedAt = 0;
    }
    loading.value = true;
    failure.value = undefined;
    try {
      const result = await load();
      if (request === revision) {
        data.value = result;
        if (result !== undefined) lastCompletedAt = Date.now();
      }
    } catch (error) {
      if (request !== revision || isAuthHandled(error)) return;
      failure.value = {
        status: error instanceof ApiError ? error.status : undefined,
        message: contestError(error),
      };
      notify.error(failure.value.message);
      if ([401, 403, 404].includes(failure.value.status ?? 0)) data.value = undefined;
    } finally {
      if (request === revision && !disposed) {
        loading.value = false;
        if (refreshMs && !failure.value && data.value !== undefined) {
          scheduleRefresh(refreshMs);
        }
      }
    }
  }

  function handleVisibilityChange() {
    if (disposed || !pauseWhenHidden) return;
    if (isDocumentHidden()) {
      clearTimer();
      return;
    }
    if (deferredLoad) {
      const { preserve } = deferredLoad;
      deferredLoad = undefined;
      void reload(preserve);
      return;
    }
    if (refreshMs && !loading.value && !failure.value && data.value !== undefined) {
      const elapsed = lastCompletedAt > 0 ? Date.now() - lastCompletedAt : Infinity;
      if (elapsed >= refreshMs || elapsed >= foregroundMinGapMs) {
        void reload(true);
      } else {
        scheduleRefresh(refreshMs - elapsed);
      }
    }
  }

  if (pauseWhenHidden && typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', handleVisibilityChange);
  }

  watch([key, () => auth.state.status, () => auth.state.user?.id], () => void reload(false), {
    immediate: true,
    flush: 'sync',
  });
  onScopeDispose(() => {
    disposed = true;
    revision += 1;
    deferredLoad = undefined;
    clearTimer();
    if (pauseWhenHidden && typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', handleVisibilityChange);
    }
  });
  return { data, loading, failure, reload };
}

export function sequence(value: unknown): number | undefined {
  if (typeof value !== 'string' || !/^\d+$/.test(value)) return undefined;
  const number = Number(value);
  return Number.isSafeInteger(number) && number <= 2147483647 ? number : undefined;
}
