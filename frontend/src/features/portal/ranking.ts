import { useNotify } from '@/shared/notify';
import { apiErrorMessage } from '@/api/errors';
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { getRanking, type RankingPage as Ranking } from './api';

export function useRanking() {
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

  async function loadRanking() {
    loading.value = true;
    failed.value = false;
    try {
      const result = await getRanking(page.value, pageSize);
      rows.value = result.items;
      total.value = result.total;
      if (result.total > 0 && page.value > Math.ceil(result.total / pageSize)) {
        await router.replace({
          query: { ...route.query, page: String(Math.ceil(result.total / pageSize)) },
        });
      }
    } catch (reason) {
      failed.value = true;
      notify.error(apiErrorMessage(reason, '排行榜加载失败。'));
    } finally {
      loading.value = false;
    }
  }

  watch(
    () => route.query.page,
    () => void loadRanking(),
    { immediate: true },
  );

  function goToPage(nextPage: number) {
    if (nextPage < 1 || nextPage > totalPages.value || nextPage === page.value) return;
    void router.push({ query: { ...route.query, page: String(nextPage) } });
  }

  return { rows, total, page, totalPages, loading, failed, loadRanking, goToPage };
}
