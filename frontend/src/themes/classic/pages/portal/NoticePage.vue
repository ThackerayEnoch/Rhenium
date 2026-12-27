<script lang="ts">
import { renderNoticeMarkdown } from '@/features/portal/markdown';
import { registerMarkdownPreview } from '../../components/markdownPreview';

const previewId = 'notice-preview';
registerMarkdownPreview(previewId, renderNoticeMarkdown);
</script>

<script setup lang="ts">
import { MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/preview.css';
import Button from 'primevue/button';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { RouterLink } from 'vue-router';
import { formatNoticeDate, noticeAuthor, useNoticeDetails } from '@/features/portal/notices';

const {
  notice,
  history,
  historyLoading,
  loading,
  failed,
  notFound,
  historyFailed,
  loadHistory,
  loadNotice,
} = useNoticeDetails();
</script>

<template>
  <div class="w-full flex gap-6 p-0 max-[991px]:flex-col" aria-label="公告详情">
    <!-- 主内容区 -->
    <div class="flex-1 bg-white dark:bg-gray-900 rounded-lg shadow-sm p-8">
      <LoadingState v-if="loading" />
      <EmptyState
        v-else-if="notFound"
        title="公告不存在或不可见"
        description="该公告可能已被删除，或暂未公开。"
      />
      <ErrorState v-else-if="failed" />
      <template v-else-if="notice">
        <div class="mb-6 border-b pb-4">
          <h1 class="text-3xl font-bold text-gray-800 dark:text-gray-300">
            {{ notice.title }}
          </h1>
          <div class="mt-2 flex items-center gap-4 text-gray-500">
            <RouterLink
              v-if="noticeAuthor(notice)"
              :to="{ name: 'User', params: { userId: notice.author?.id ?? notice.author_id } }"
              class="inline-flex items-center transition-colors hover:text-primary hover:underline"
              :aria-label="`查看发布者 ${noticeAuthor(notice)} 的个人主页`"
            >
              <i class="pi pi-user mr-2" aria-hidden="true"></i>
              {{ noticeAuthor(notice) }}
            </RouterLink>
            <span class="flex items-center">
              <i class="pi pi-clock mr-2" aria-hidden="true"></i>
              {{ formatNoticeDate(notice.created_at) }}
            </span>
          </div>
        </div>
        <MdPreview
          :id="previewId"
          :model-value="notice.content"
          class="prose max-w-none text-gray-700"
          no-mermaid
          no-katex
          no-highlight
        />
      </template>
      <Button v-if="failed" label="重试" severity="secondary" text @click="loadNotice" />
    </div>

    <!-- 历史公告栏 -->
    <div
      class="w-96 bg-white dark:bg-gray-900 rounded-lg shadow-sm p-6 overflow-y-auto max-[991px]:w-full"
    >
      <h2 class="text-xl font-semibold mb-4 text-gray-700 dark:text-gray-300 border-b pb-2">
        <i class="pi pi-history mr-2" aria-hidden="true"></i>
        历史公告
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
      <template v-else>
        <RouterLink
          v-for="item in history"
          :key="item.id"
          :to="`/notices/${item.id}`"
          class="block group p-4 mb-2 rounded-lg cursor-pointer transition-colors"
          :class="{
            'bg-blue-50 dark:bg-blue-900 border border-blue-200 dark:border-blue-700':
              item.id === notice?.id,
            'hover:bg-gray-50 dark:hover:bg-gray-700': item.id !== notice?.id,
          }"
          :aria-current="item.id === notice?.id ? 'page' : undefined"
        >
          <div class="flex justify-between items-start">
            <h3 class="font-medium text-gray-800 dark:text-gray-200 mb-1">{{ item.title }}</h3>
          </div>
          <p class="text-sm text-gray-700 dark:text-gray-300 truncate">
            <template v-if="noticeAuthor(item)">{{ noticeAuthor(item) }} · </template>
            {{ formatNoticeDate(item.created_at) }}
          </p>
        </RouterLink>
      </template>
      <Button
        v-if="historyFailed"
        label="重试历史公告"
        severity="secondary"
        text
        @click="loadHistory"
      />
    </div>
  </div>
</template>

<style scoped>
/* 配置Prose样式继承 */
:deep(.prose) {
  max-width: none !important;
  font-size: 15px;
  line-height: 1.7;
}

:deep(.prose h2) {
  @apply text-2xl font-semibold mt-8 mb-4 text-gray-800;
}

:deep(.prose p) {
  @apply mb-4 text-gray-700;
}
</style>
