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

export function useContestResource<T>(
  key: Readonly<Ref<unknown>>,
  load: () => Promise<T> | undefined,
  refreshMs?: number,
) {
  const auth = useAuthSession();
  const notify = useNotify();
  const data = shallowRef<T>();
  const loading = ref(false);
  const failure = shallowRef<{ status?: number; message: string }>();
  let revision = 0;
  let disposed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function reload(preserve = true) {
    if (disposed) return;
    const request = ++revision;
    clearTimeout(timer);
    if (!preserve) data.value = undefined;
    loading.value = true;
    failure.value = undefined;
    try {
      const result = await load();
      if (request === revision) data.value = result;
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
          timer = setTimeout(() => void reload(), refreshMs);
        }
      }
    }
  }

  watch([key, () => auth.state.status, () => auth.state.user?.id], () => void reload(false), {
    immediate: true,
    flush: 'sync',
  });
  onScopeDispose(() => {
    disposed = true;
    revision += 1;
    clearTimeout(timer);
  });
  return { data, loading, failure, reload };
}

export function sequence(value: unknown): number | undefined {
  if (typeof value !== 'string' || !/^\d+$/.test(value)) return undefined;
  const number = Number(value);
  return Number.isSafeInteger(number) && number <= 2147483647 ? number : undefined;
}
