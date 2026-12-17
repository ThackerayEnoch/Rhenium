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
  <section class="portal-home" aria-label="首页">
    <div class="portal-home-container">
      <div class="portal-home-image-card">
        <div class="portal-home-image-frame" aria-hidden="true" />
      </div>
    </div>

    <div class="portal-home-container">
      <section class="portal-notice-card" aria-labelledby="home-notices-title">
        <h1 id="home-notices-title">系统公告</h1>
        <LoadingState v-if="loading" />
        <ErrorState v-else-if="failed" />
        <EmptyState
          v-else-if="notices.length === 0"
          title="暂无公告"
          description="目前没有可显示的系统公告。"
        />
        <ul v-else class="portal-notice-list">
          <li v-for="notice in notices" :key="notice.id">
            <RouterLink :to="`/notices/${notice.id}`">{{ notice.title }}</RouterLink>
            <time :datetime="notice.created_at">{{ formatDate(notice.created_at) }}</time>
          </li>
        </ul>
        <Button v-if="failed" label="重试" severity="secondary" text @click="loadNotices" />
      </section>
    </div>

    <div class="portal-home-container portal-home-footer-container">
      <footer class="portal-home-footer">
        <p>推荐浏览器：Chrome Edge Firefox</p>
        <p>© {{ new Date().getFullYear() }} Rhenium 在线评测系统</p>
      </footer>
    </div>
  </section>
</template>
