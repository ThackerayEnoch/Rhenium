<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import Button from 'primevue/button';
import { ApiError } from '@/api/errors';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { getNotice, listNotices, type Notice } from '@/features/portal/api';
import { renderNoticeMarkdown } from '@/features/portal/markdown';

const route = useRoute();
const notice = ref<Notice | null>(null);
const history = ref<Notice[]>([]);
const historyLoading = ref(true);
const loading = ref(true);
const failed = ref(false);
const notFound = ref(false);
const historyFailed = ref(false);
const noticeId = computed(() => {
  const raw = route.params.noticeId;
  const value = Array.isArray(raw) ? raw[0] : raw;
  if (!value || !/^\d+$/.test(value)) return null;
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
});
const renderedContent = computed(() =>
  notice.value ? renderNoticeMarkdown(notice.value.content) : '',
);

async function loadHistory() {
  historyLoading.value = true;
  historyFailed.value = false;
  try {
    history.value = (await listNotices(1, 50)).items;
  } catch {
    historyFailed.value = true;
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
    notice.value = await getNotice(noticeId.value);
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) notFound.value = true;
    else failed.value = true;
  } finally {
    loading.value = false;
  }
}

watch(noticeId, () => void loadNotice(), { immediate: true });
void loadHistory();

function formatDate(value: string) {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? '—' : date.toLocaleString('zh-CN');
}
</script>

<template>
  <section
    class="grid grid-cols-[minmax(0,1fr)_24rem] items-start gap-6 max-[991px]:grid-cols-1"
    aria-label="公告详情"
  >
    <article class="min-h-[32rem] rounded-lg bg-surface-card p-8 shadow-sm">
      <LoadingState v-if="loading" />
      <EmptyState
        v-else-if="notFound"
        title="公告不存在或不可见"
        description="该公告可能已被删除，或暂未公开。"
      />
      <ErrorState v-else-if="failed" />
      <template v-else-if="notice">
        <header class="mb-6 border-b border-surface pb-4">
          <h1 class="m-0 break-words text-3xl font-bold leading-snug text-surface-900">
            {{ notice.title }}
          </h1>
          <div class="mt-2 flex flex-wrap gap-4 text-surface-500">
            <time :datetime="notice.created_at">
              <i class="pi pi-clock" aria-hidden="true" />
              {{ formatDate(notice.created_at) }}
            </time>
          </div>
        </header>
        <div
          class="prose prose-slate max-w-none text-[0.9375rem] leading-7 dark:prose-invert"
          v-html="renderedContent"
        />
      </template>
      <Button v-if="failed" label="重试" severity="secondary" text @click="loadNotice" />
    </article>

    <aside
      class="max-h-[70vh] overflow-y-auto rounded-lg bg-surface-card p-6 shadow-sm"
      aria-labelledby="notice-history-title"
    >
      <h2
        id="notice-history-title"
        class="mb-4 flex items-center gap-2 border-b border-surface pb-3 text-xl font-semibold text-surface-700"
      >
        <i class="pi pi-history" aria-hidden="true" />历史公告
      </h2>
      <LoadingState v-if="historyLoading" />
      <EmptyState
        v-else-if="history.length === 0 && historyFailed"
        title="历史公告暂不可用"
        description="请稍后重试。"
      />
      <EmptyState
        v-else-if="history.length === 0"
        title="暂无历史公告"
        description="目前没有可显示的系统公告。"
      />
      <div v-else class="grid gap-2">
        <RouterLink
          v-for="item in history"
          :key="item.id"
          :to="`/notices/${item.id}`"
          class="block rounded-lg border border-transparent p-4 text-inherit no-underline hover:bg-surface-hover"
          :class="
            item.id === notice?.id
              ? 'border-blue-200 bg-blue-50 dark:border-blue-700 dark:bg-blue-900'
              : ''
          "
          :aria-current="item.id === notice?.id ? 'page' : undefined"
        >
          <h3 class="mb-1 text-base font-medium text-surface-900">{{ item.title }}</h3>
          <time class="text-sm text-surface-500" :datetime="item.created_at">{{
            formatDate(item.created_at)
          }}</time>
        </RouterLink>
      </div>
      <Button
        v-if="historyFailed"
        label="重试历史公告"
        severity="secondary"
        text
        @click="loadHistory"
      />
    </aside>
  </section>
</template>
