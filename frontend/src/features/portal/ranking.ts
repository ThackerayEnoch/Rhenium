import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { apiErrorMessage, isAuthHandled } from '@/api/errors';
import { authSessionKey } from '@/features/auth/injection';
import { computed, inject, onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { getPublicProfile, getRanking, type RankingPage as Ranking } from './api';

export interface MyRankingSummary {
  id: number;
  nickname: string;
  avatar_url?: string | null;
  rank: number | null;
  solved_count: number;
  submission_count: number;
  ac_count: number;
  last_solved_at?: string | null;
}

export function useRanking() {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const auth = inject(authSessionKey, null);
  const rows = ref<Ranking['items']>([]);
  const total = ref(0);
  const pageSize = 20;
  const loading = ref(true);
  const failed = ref(false);
  const myProfile = ref<MyRankingSummary | null>(null);
  const myProfileLoading = ref(false);
  const notify = useNotify();

  const currentUserId = computed(() => auth?.state.user?.id ?? null);
  const page = computed(() => {
    const value = Number(route.query.page ?? 1);
    return Number.isSafeInteger(value) && value > 0 ? value : 1;
  });
  const totalPages = computed(() => Math.max(1, Math.ceil(total.value / pageSize)));

  const mySummary = computed<MyRankingSummary | null>(() => {
    const uid = currentUserId.value;
    if (uid === null) return null;
    if (myProfile.value && myProfile.value.id === uid) return myProfile.value;
    const row = rows.value.find((item) => item.id === uid);
    if (!row) return null;
    return {
      id: row.id,
      nickname: row.nickname,
      avatar_url: row.avatar_url,
      rank: row.rank,
      solved_count: row.solved_count,
      submission_count: row.submission_count,
      ac_count: row.ac_count,
      last_solved_at: row.last_solved_at,
    };
  });

  const myRankPage = computed(() => {
    const rank = mySummary.value?.rank;
    return rank != null && rank > 0 ? Math.ceil(rank / pageSize) : null;
  });

  let requestSeq = 0;
  let profileSeq = 0;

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

  async function loadMyProfile() {
    const uid = currentUserId.value;
    const request = ++profileSeq;
    if (uid === null) {
      myProfile.value = null;
      myProfileLoading.value = false;
      return;
    }
    myProfileLoading.value = true;
    try {
      const profile = await getPublicProfile(uid, client);
      if (request !== profileSeq || currentUserId.value !== uid) return;
      myProfile.value = {
        id: profile.id,
        nickname: profile.nickname,
        avatar_url: profile.avatar_url,
        rank: profile.stats.rank ?? null,
        solved_count: profile.stats.solved_count,
        submission_count: profile.stats.submission_count,
        ac_count: profile.stats.ac_count,
        last_solved_at: profile.stats.last_solved_at,
      };
    } catch {
      if (request === profileSeq && currentUserId.value === uid) {
        myProfile.value = null;
      }
    } finally {
      if (request === profileSeq) myProfileLoading.value = false;
    }
  }

  function refresh() {
    void loadRanking();
    void loadMyProfile();
  }

  watch(
    () => route.query.page,
    () => void loadRanking(),
    { immediate: true, flush: 'sync' },
  );

  watch(currentUserId, () => void loadMyProfile(), { immediate: true });

  onScopeDispose(() => {
    ++requestSeq;
    ++profileSeq;
  });

  function goToPage(nextPage: number) {
    if (nextPage < 1 || nextPage > totalPages.value || nextPage === page.value) return;
    void router.push({ query: { ...route.query, page: String(nextPage) } });
  }

  return {
    rows,
    total,
    page,
    pageSize,
    loading,
    failed,
    currentUserId,
    mySummary,
    myProfileLoading,
    myRankPage,
    loadRanking,
    refresh,
    goToPage,
  };
}
