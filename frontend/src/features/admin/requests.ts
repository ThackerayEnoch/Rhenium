import { computed, onScopeDispose, ref, shallowRef } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { ApiError } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import { hasAdminPermission } from './access';

export function useAdminActor() {
  const auth = useAuthSession();
  const user = computed(() => (auth.state.status === 'authenticated' ? auth.state.user : null));
  return { user, permits: (permission: string) => hasAdminPermission(user.value, permission) };
}

function useAdminError() {
  const auth = useAuthSession();
  const route = useRoute();
  const router = useRouter();

  return (reason: unknown) => {
    if (reason instanceof ApiError) {
      if (reason.status === 401 && auth.state.status === 'authenticated') {
        auth.invalidateSession();
        void router.replace({ name: 'Login', query: { redirect: route.fullPath } });
      }
      const details: Partial<Record<string, string>> = {
        USER_ALREADY_EXISTS: '用户名已存在，请核对待提交的数据。',
        VALIDATION_FAILED: '输入未通过服务端校验，请检查内容后重试。',
      };
      return (
        details[reason.code] ?? (reason.status === 400 ? '操作未通过服务端校验。' : reason.message)
      );
    }
    return '请求结果未确认，请检查网络并刷新相关列表。';
  };
}

export function useAdminQuery<T>(query: () => Promise<T>) {
  const data = shallowRef<T>();
  const loading = ref(false);
  const error = ref('');
  const message = useAdminError();
  let sequence = 0;

  async function load() {
    const request = ++sequence;
    loading.value = true;
    error.value = '';
    try {
      const result = await query();
      if (request === sequence) data.value = result;
    } catch (reason) {
      if (request === sequence) {
        data.value = undefined;
        error.value = message(reason);
      }
    } finally {
      if (request === sequence) loading.value = false;
    }
  }

  function clear() {
    sequence += 1;
    data.value = undefined;
    loading.value = false;
    error.value = '';
  }

  onScopeDispose(clear);
  return { data, loading, error, load, clear };
}

export function useAdminAction() {
  const busy = ref(false);
  const error = ref('');
  const message = useAdminError();
  let active = true;
  onScopeDispose(() => {
    active = false;
  });

  async function run(action: () => Promise<unknown>) {
    if (busy.value) return false;
    busy.value = true;
    error.value = '';
    try {
      await action();
      return active;
    } catch (reason) {
      if (active) error.value = message(reason);
      return false;
    } finally {
      if (active) busy.value = false;
    }
  }

  return { busy, error, run };
}
