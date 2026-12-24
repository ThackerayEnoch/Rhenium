import { isAuthHandled } from '@/api/errors';
import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useAuthSession } from '@/features/auth/injection';
import { listProblemTags } from '@/features/problems/api';
import { issueError, listIssues } from './api';

export function useIssueTags() {
  const client = useApiClient();
  const tags = shallowRef<Awaited<ReturnType<typeof listProblemTags>>>([]);
  const tagsFailed = ref(false);
  const notify = useNotify();

  async function loadTags() {
    tagsFailed.value = false;
    try {
      tags.value = await listProblemTags(undefined, client);
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      tagsFailed.value = true;
      notify.error(issueError(reason, '标签加载失败。'));
    }
  }
  void loadTags();

  return { tags, tagsFailed, loadTags };
}

export function useIssueCatalog() {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const auth = useAuthSession();
  const user = computed(() => (auth.state.status === 'authenticated' ? auth.state.user : null));
  const status = ref(-1);
  const showClosed = ref(false);
  const priority = ref(-1);
  const tagId = ref(-1);
  const mine = computed(() => user.value !== null && route.query.mine === 'true');
  const page = ref(1);
  const pageSize = ref(10);
  const result = shallowRef<Awaited<ReturnType<typeof listIssues>>>();
  const loading = ref(false);
  const error = ref('');
  const notify = useNotify();
  const requestVersion = ref(0);
  const filters = [status, showClosed, priority, tagId, mine, () => user.value?.id] as const;

  async function setMine(next: boolean) {
    const target = { name: 'Issues', query: next ? { mine: 'true' } : {} };
    await router.push(
      next && !user.value
        ? { name: 'Login', query: { redirect: router.resolve(target).fullPath } }
        : target,
    );
  }

  watch(
    filters,
    () => {
      page.value = 1;
      result.value = undefined;
    },
    { flush: 'sync' },
  );

  function reload() {
    requestVersion.value += 1;
  }

  watch([...filters, page, pageSize], reload, { flush: 'sync' });
  onScopeDispose(reload);

  watch(
    requestVersion,
    async (version) => {
      loading.value = true;
      error.value = '';
      try {
        const response = await listIssues(
          {
            status: status.value >= 0 ? status.value : undefined,
            exclude_closed: !showClosed.value && status.value !== 4 ? true : undefined,
            priority: priority.value >= 0 ? priority.value : undefined,
            tag_id: tagId.value >= 0 ? tagId.value : undefined,
            mine: mine.value || undefined,
            page: page.value,
            page_size: pageSize.value,
          },
          client,
        );
        if (version === requestVersion.value) result.value = response;
      } catch (reason) {
        if (isAuthHandled(reason)) return;
        if (version === requestVersion.value) {
          result.value = undefined;
          error.value = issueError(reason, '获取问题列表失败，请重试。');
          notify.error(error.value);
        }
      } finally {
        if (version === requestVersion.value) loading.value = false;
      }
    },
    { immediate: true },
  );

  return {
    status,
    showClosed,
    priority,
    tagId,
    mine,
    setMine,
    page,
    pageSize,
    result,
    loading,
    error,
    reload,
    ...useIssueTags(),
  };
}
