import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { apiErrorMessage, isAuthHandled } from '@/api/errors';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { getRanking, type RankingPage as Ranking } from './api';

export function useRanking() {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const rows = ref<Ranking['items']>([]);
  const total = ref(0);
  const pageSize = 20;
  const loading = ref(true);
  const failed = ref(false);
  const notify = useNotify();
  const page = computed(() => {
    const value = Number(route.query.page ?? 1);
    return Number.isSafeInteger(value) && value > 0 ? value : 1;
  });
  const totalPages = computed(() => Math.max(1, Math.ceil(total.value / pageSize)));
  let requestSeq = 0;

  async function loadRanking() {
    const request = ++requestSeq;
    const requestedPage = page.value;
    const isCurrent = () => request === requestSeq && page.value === requestedPage;
    loading.value = true;
    failed.value = false;
    try {
      const result = await getRanking(requestedPage, pageSize, client);
      if (!isCurrent()) return;
      rows.value = result.items;
      total.value = result.total;
      if (result.total > 0 && requestedPage > totalPages.value) {
        await router.replace({
          query: { ...route.query, page: String(totalPages.value) },
        });
      }
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (!isCurrent()) return;
      failed.value = true;
      notify.error(apiErrorMessage(reason, '排行榜加载失败。'));
    } finally {
      if (isCurrent()) loading.value = false;
    }
  }

  watch(
    () => route.query.page,
    () => void loadRanking(),
    { immediate: true, flush: 'sync' },
  );
  onScopeDispose(() => {
    ++requestSeq;
  });

  function goToPage(nextPage: number) {
    if (nextPage < 1 || nextPage > totalPages.value || nextPage === page.value) return;
    void router.push({ query: { ...route.query, page: String(nextPage) } });
  }

  return { rows, total, page, pageSize, loading, failed, loadRanking, goToPage };
}
