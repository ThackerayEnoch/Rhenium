import { computed, onScopeDispose, ref, shallowRef } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import { useNotify } from '@/shared/notify';
import { hasAdminPermission } from './access';

export function useAdminActor() {
  const auth = useAuthSession();
  const user = computed(() => (auth.state.status === 'authenticated' ? auth.state.user : null));
  return { user, permits: (permission: string) => hasAdminPermission(user.value, permission) };
}

export function useAdminError() {
  const auth = useAuthSession();
  const route = useRoute();
  const router = useRouter();

  return (reason: unknown) => {
    if (isAuthHandled(reason)) return '';
    if (reason instanceof ApiError) {
      if (reason.status === 401 && auth.state.status === 'authenticated') {
        auth.invalidateSession();
        void router.replace({ name: 'Login', query: { redirect: route.fullPath } });
      }
      const details: Partial<Record<string, string>> = {
        PROBLEM_ALREADY_EXISTS: '展示 ID 已存在。',
        PROBLEM_LOCKED_BY_ACTIVE_CONTEST: '题目仍用于未结束的可见竞赛，当前不能公开。',
        PERM_RESOURCE_OWNERSHIP_REQUIRED: '当前账号无权管理该资源。',
        PROBLEM_TESTCASE_INVALID: '测试数据未通过校验，请检查文件名、配对及内容。',
        TAG_ALREADY_EXISTS: '标签名称已存在。',
        USER_ALREADY_EXISTS: '用户名已存在，请核对待提交的数据。',
        VALIDATION_FAILED: '输入未通过服务端校验，请检查内容后重试。',
      };
      return (
        (reason.status >= 400 && reason.status < 500 ? reason.serverMessage : undefined) ??
        (reason.status < 500 ? details[reason.code] : undefined) ??
        (reason.status === 400 ? '操作未通过服务端校验。' : reason.message)
      );
    }
    return '请求结果未确认，请检查网络并刷新相关列表。';
  };
}

type AdminRequestOptions = { notifyError?: boolean };

export function useAdminQuery<T>(
  query: () => Promise<T>,
  { notifyError = true }: AdminRequestOptions = {},
) {
  const data = shallowRef<T>();
  const loading = ref(false);
  const error = ref('');
  const message = useAdminError();
  const notify = useNotify();
  let sequence = 0;

  async function loadLatest() {
    const request = ++sequence;
    loading.value = true;
    error.value = '';
    try {
      const result = await query();
      if (request === sequence) {
        data.value = result;
        return true;
      }
    } catch (reason) {
      if (request === sequence && !isAuthHandled(reason)) {
        data.value = undefined;
        error.value = message(reason);
        if (notifyError && error.value) notify.error(error.value);
      }
    } finally {
      if (request === sequence) loading.value = false;
    }
    return false;
  }

  async function load() {
    await loadLatest();
  }

  function reset(value?: T) {
    sequence += 1;
    data.value = value;
    loading.value = false;
    error.value = '';
  }

  const clear = () => reset();
  onScopeDispose(clear);
  return { data, loading, error, load, loadLatest, clear, reset };
}

export function useAdminAction({ notifyError = true }: AdminRequestOptions = {}) {
  const busy = ref(false);
  const error = ref('');
  const message = useAdminError();
  const notify = useNotify();
  let sequence = 0;
  function clear() {
    sequence += 1;
    busy.value = false;
    error.value = '';
  }
  onScopeDispose(clear);

  async function run(action: () => Promise<unknown>) {
    if (busy.value) return false;
    const request = ++sequence;
    busy.value = true;
    error.value = '';
    try {
      await action();
      return request === sequence;
    } catch (reason) {
      if (request === sequence && !isAuthHandled(reason)) {
        error.value = message(reason);
        if (notifyError && error.value) notify.error(error.value);
      }
      return false;
    } finally {
      if (request === sequence) busy.value = false;
    }
  }

  return { busy, error, run, clear };
}
