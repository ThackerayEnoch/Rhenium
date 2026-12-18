<script setup lang="ts">
import { MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/preview.css';
import Button from 'primevue/button';
import { useContestAnnouncements } from '@/features/contests/announcements';
import { renderContestMarkdown } from '@/features/contests/markdown';
import { registerIndexedMarkdownPreview } from '../../components/markdownPreview';
import { layoutConfig } from '../../layout/layout';
import { formatDate } from './presentation';

const { contestId } = defineProps<{ contestId: number }>();
const {
  data: notifications,
  failure,
  loading,
  reload,
  authors,
} = useContestAnnouncements(() => contestId);
registerIndexedMarkdownPreview('contest-announcement', renderContestMarkdown);
</script>

<template>
  <div
    class="w-full h-full flex flex-col bg-white dark:bg-gray-800 rounded-lg shadow-sm min-h-[500px]"
  >
    <!-- Header -->
    <div class="flex items-center px-6 py-4 border-b border-gray-200 dark:border-gray-700">
      <svg
        xmlns="http://www.w3.org/2000/svg"
        class="h-5 w-5 text-blue-600 dark:text-blue-400 mr-2"
        fill="none"
        viewBox="0 0 24 24"
        stroke="currentColor"
      >
        <path
          stroke-linecap="round"
          stroke-linejoin="round"
          stroke-width="2"
          d="M11 5.882V19.24a1.76 1.76 0 01-3.417.592l-2.147-6.15M18 13a3 3 0 100-6M5.436 13.683A4.001 4.001 0 017 6h1.832c4.1 0 7.625-1.234 9.168-3v14c-1.543-1.766-5.067-3-9.168-3H7a3.988 3.988 0 01-1.564-.317z"
        />
      </svg>
      <h2 class="text-lg font-medium text-gray-800 dark:text-gray-200">公告 (Notifications)</h2>
    </div>

    <!-- Content Area -->
    <div class="flex-1 p-6 overflow-y-auto">
      <p v-if="failure" role="alert">
        {{ failure.message }} <Button label="重试" text @click="reload()" />
      </p>

      <div
        v-if="!loading && !failure && !notifications?.length"
        class="flex flex-col items-center justify-center h-64 text-gray-400"
      >
        <svg
          xmlns="http://www.w3.org/2000/svg"
          class="h-12 w-12 mb-2 opacity-50"
          fill="none"
          viewBox="0 0 24 24"
          stroke="currentColor"
        >
          <path
            stroke-linecap="round"
            stroke-linejoin="round"
            stroke-width="1.5"
            d="M20 13V6a2 2 0 00-2-2H6a2 2 0 00-2 2v7m16 0v5a2 2 0 01-2 2H6a2 2 0 01-2-2v-5m16 0h-2.586a1 1 0 00-.707.293l-2.414 2.414a1 1 0 01-.707.293h-3.172a1 1 0 01-.707-.293l-2.414-2.414A1 1 0 006.586 13H4"
          />
        </svg>
        <span>暂无公告</span>
      </div>
      <div
        v-for="note in notifications"
        :key="note.id"
        class="bg-gray-50 dark:bg-gray-700/50 border border-gray-100 dark:border-gray-700 rounded-lg p-4 hover:shadow-md transition-shadow duration-200 mb-4"
      >
        <div class="flex justify-between items-start mb-2">
          <h3 class="text-lg font-semibold text-gray-800 dark:text-gray-100">{{ note.title }}</h3>
          <span
            class="text-xs text-gray-500 dark:text-gray-400 bg-gray-200 dark:bg-gray-600 px-2 py-1 rounded-full"
          >
            {{ formatDate(note.created_at) }}
          </span>
        </div>
        <div class="text-gray-600 dark:text-gray-300 leading-relaxed">
          <MdPreview
            :id="`contest-announcement-${note.id}`"
            no-mermaid
            no-katex
            no-highlight
            :modelValue="note.content"
            :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
            class="!bg-transparent !p-0"
          />
        </div>
        <div class="mt-3 text-right">
          <span class="text-xs text-gray-400 dark:text-gray-500"
            >发布者: {{ authors.get(note.author_id) }}</span
          >
        </div>
      </div>
    </div>
  </div>
</template>
<style scoped>
/* Custom scrollbar for the list areas if needed */
::-webkit-scrollbar {
  width: 6px;
  height: 6px;
}

::-webkit-scrollbar-track {
  background: transparent;
}

::-webkit-scrollbar-thumb {
  background: #cbd5e1;
  border-radius: 3px;
}

::-webkit-scrollbar-thumb:hover {
  background: #94a3b8;
}

.dark ::-webkit-scrollbar-thumb {
  background: #475569;
}

.dark ::-webkit-scrollbar-thumb:hover {
  /* 调整 MdPreview 样式 */
  :deep(.md-editor-preview-wrapper) {
    padding: 0;
  }

  :deep(.md-editor-preview) {
    font-size: 0.875rem;
    /* text-sm */
    line-height: 1.6;
    color: inherit;
  }

  background: #64748b;
}
</style>
