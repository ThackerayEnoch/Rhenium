import { computed, ref, shallowRef, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useAuthSession } from '@/features/auth/injection';
import { listProblemTags } from '@/features/problems/api';
import { issueError, listIssues } from './api';

export function useIssueTags() {
  const tags = shallowRef<Awaited<ReturnType<typeof listProblemTags>>>([]);
  const tagsFailed = ref(false);

  async function loadTags() {
    tagsFailed.value = false;
    try {
      tags.value = await listProblemTags();
    } catch {
      tagsFailed.value = true;
    }
  }
  void loadTags();

  return { tags, tagsFailed, loadTags };
}

export function useIssueCatalog() {
  const route = useRoute();
  const router = useRouter();
  const auth = useAuthSession();
  const user = computed(() => (auth.state.status === 'authenticated' ? auth.state.user : null));
  const status = ref(-1);
  const priority = ref(-1);
  const tagId = ref(-1);
  const mine = computed(() => user.value !== null && route.query.mine === 'true');
  const page = ref(1);
  const pageSize = ref(10);
  const result = shallowRef<Awaited<ReturnType<typeof listIssues>>>();
  const loading = ref(false);
  const error = ref('');
  const retry = ref(0);

  async function setMine(next: boolean) {
    const target = { name: 'Issues', query: next ? { mine: 'true' } : {} };
    await router.push(
      next && !user.value
        ? { name: 'Login', query: { redirect: router.resolve(target).fullPath } }
        : target,
    );
  }

  watch(
    [status, priority, tagId, mine, () => user.value?.id],
    () => {
      page.value = 1;
      result.value = undefined;
    },
    { flush: 'sync' },
  );

  watch(
    [status, priority, tagId, mine, page, pageSize, () => user.value?.id, retry],
    async (_, __, onCleanup) => {
      let current = true;
      onCleanup(() => {
        current = false;
      });
      loading.value = true;
      error.value = '';
      try {
        const response = await listIssues({
          status: status.value >= 0 ? status.value : undefined,
          priority: priority.value >= 0 ? priority.value : undefined,
          tag_id: tagId.value >= 0 ? tagId.value : undefined,
          mine: mine.value || undefined,
          page: page.value,
          page_size: pageSize.value,
        });
        if (current) result.value = response;
      } catch (reason) {
        if (current) {
          result.value = undefined;
          error.value = issueError(reason, '获取问题列表失败，请重试。');
        }
      } finally {
        if (current) loading.value = false;
      }
    },
    { immediate: true },
  );

  return {
    status,
    priority,
    tagId,
    mine,
    setMine,
    page,
    pageSize,
    result,
    loading,
    error,
    reload: () => {
      retry.value += 1;
    },
    ...useIssueTags(),
  };
}
