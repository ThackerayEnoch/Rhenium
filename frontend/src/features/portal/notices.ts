import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onMounted, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { ApiError, apiErrorMessage, isAuthHandled } from '@/api/errors';
import { getNotice, listNotices, type Notice } from './api';

export function useHomeNotices() {
  const client = useApiClient();
  const notices = ref<Notice[]>([]);
  const loading = ref(true);
  const failed = ref(false);
  const notify = useNotify();

  async function loadNotices() {
    loading.value = true;
    failed.value = false;
    try {
      const result = await listNotices(1, 5, client);
      notices.value = result.items;
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      failed.value = true;
      notify.error(apiErrorMessage(reason, '公告加载失败。'));
    } finally {
      loading.value = false;
    }
  }

  onMounted(() => void loadNotices());

  return { notices, loading, failed, loadNotices };
}

const noticeDate = new Intl.DateTimeFormat('sv-SE', {
  year: 'numeric',
  month: '2-digit',
  day: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  hourCycle: 'h23',
});

export function noticeAuthor({ author }: Notice) {
  return author?.nickname || author?.username || '';
}

export function formatNoticeDate(value: string) {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? '—' : noticeDate.format(date);
}

export function useNoticeDetails() {
  const client = useApiClient();
  const route = useRoute();
  const notice = ref<Notice | null>(null);
  const history = ref<Notice[]>([]);
  const historyLoading = ref(true);
  const loading = ref(true);
  const failed = ref(false);
  const notify = useNotify();
  const notFound = ref(false);
  const historyFailed = ref(false);
  const noticeId = computed(() => {
    const raw = route.params.noticeId;
    const value = Array.isArray(raw) ? raw[0] : raw;
    if (!value || !/^\d+$/.test(value)) return null;
    const parsed = Number(value);
    return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
  });

  async function loadHistory() {
    historyLoading.value = true;
    historyFailed.value = false;
    try {
      history.value = (await listNotices(1, 50, client)).items;
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      historyFailed.value = true;
      notify.error(apiErrorMessage(reason, '历史公告加载失败。'));
    } finally {
      historyLoading.value = false;
    }
  }

  async function loadNotice() {
    loading.value = true;
    failed.value = false;
    notFound.value = false;
    notice.value = null;
    if (noticeId.value === null) {
      notFound.value = true;
      loading.value = false;
      return;
    }
    try {
      notice.value = await getNotice(noticeId.value, client);
    } catch (error) {
      if (isAuthHandled(error)) return;
      if (error instanceof ApiError && error.status === 404) notFound.value = true;
      else failed.value = true;
      notify.error(apiErrorMessage(error, notFound.value ? '公告不存在。' : '公告加载失败。'));
    } finally {
      loading.value = false;
    }
  }

  watch(noticeId, () => void loadNotice(), { immediate: true });
  void loadHistory();

  return {
    history,
    notice,
    historyLoading,
    loading,
    failed,
    notFound,
    historyFailed,
    loadHistory,
    loadNotice,
  };
}
