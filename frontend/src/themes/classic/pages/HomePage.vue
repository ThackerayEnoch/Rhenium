<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { listNotices, type Notice } from '@/features/portal/api';

const notices = ref<Notice[]>([]);
const loading = ref(true);
const failed = ref(false);

async function loadNotices() {
  loading.value = true;
  failed.value = false;
  try {
    const result = await listNotices(1, 5);
    notices.value = result.items;
  } catch {
    failed.value = true;
  } finally {
    loading.value = false;
  }
}

onMounted(() => void loadNotices());

function formatDate(value: string) {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? '—' : date.toLocaleDateString('zh-CN');
}
</script>

<template>
  <section class="flex min-h-[calc(100vh-8rem)] w-full flex-col gap-8" aria-label="首页">
    <div class="mx-auto w-full px-4">
      <div class="rounded-lg border border-surface bg-surface-card p-4 shadow-sm">
        <div class="portal-home-image-frame h-64 rounded-lg bg-surface-100" aria-hidden="true" />
      </div>
    </div>

    <div class="mx-auto w-full px-4">
      <section
        class="overflow-hidden rounded-lg border border-surface bg-surface-card shadow-sm"
        aria-labelledby="home-notices-title"
      >
        <h1
          id="home-notices-title"
          class="m-0 border-b border-surface bg-surface-50 px-6 py-4 text-2xl font-bold text-red-700"
        >
          系统公告
        </h1>
        <LoadingState v-if="loading" />
        <ErrorState v-else-if="failed" />
        <EmptyState
          v-else-if="notices.length === 0"
          title="暂无公告"
          description="目前没有可显示的系统公告。"
        />
        <ul v-else class="m-0 list-none p-0">
          <li
            v-for="notice in notices"
            :key="notice.id"
            class="flex min-h-13 items-center justify-between gap-4 border-b border-surface px-6 py-3 hover:bg-surface-hover"
          >
            <RouterLink
              class="truncate text-surface-700 no-underline"
              :to="`/notices/${notice.id}`"
              >{{ notice.title }}</RouterLink
            >
            <time class="shrink-0 text-sm text-surface-500" :datetime="notice.created_at">{{
              formatDate(notice.created_at)
            }}</time>
          </li>
        </ul>
        <Button v-if="failed" label="重试" severity="secondary" text @click="loadNotices" />
      </section>
    </div>

    <div class="mx-auto w-full px-4">
      <footer class="w-full border-t border-surface py-6 text-center text-sm text-surface-500">
        <p>推荐浏览器：Chrome Edge Firefox</p>
        <p>© {{ new Date().getFullYear() }} Rhenium 在线评测系统</p>
      </footer>
    </div>
  </section>
</template>
