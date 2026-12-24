import { useApiClient } from '@/api/client';
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useAuthSession } from '@/features/auth/injection';
import { positiveId } from '@/features/submissions/progress';
import { listContests } from './api';
import { useContestResource } from './resource';

export const contestPageSize = 30;

export function useContestHall() {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const auth = useAuthSession();
  const keyword = ref('');
  const memberFilter = ref('all');
  const page = computed(() => positiveId(route.query.page) ?? 1);
  const joined = computed(
    () => auth.state.status === 'authenticated' && route.query.joined !== 'false',
  );
  const request = useContestResource(
    computed(() => route.fullPath),
    () =>
      listContests(
        {
          page: page.value,
          page_size: contestPageSize,
          keyword: typeof route.query.keyword === 'string' ? route.query.keyword : undefined,
          joined: joined.value || undefined,
        },
        client,
      ),
  );
  watch(
    [() => route.fullPath, () => auth.state.user?.id],
    () => {
      keyword.value = typeof route.query.keyword === 'string' ? route.query.keyword : '';
      memberFilter.value = joined.value ? 'own' : 'all';
    },
    { immediate: true },
  );

  function navigate(next: number, reset = false) {
    const query = reset
      ? {
          keyword: keyword.value.trim() || undefined,
          joined: memberFilter.value === 'own' ? 'true' : 'false',
        }
      : { ...route.query };
    const target = { name: 'Contests', query: { ...query, page: next === 1 ? undefined : next } };
    if (query.joined === 'true' && auth.state.status !== 'authenticated') {
      void router.push({ name: 'Login', query: { redirect: router.resolve(target).fullPath } });
      return;
    }
    void router.push(target);
  }
  return { ...request, keyword, memberFilter, page, navigate };
}
