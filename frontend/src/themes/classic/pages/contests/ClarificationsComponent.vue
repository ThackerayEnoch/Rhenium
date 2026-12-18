<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import { MdEditor, MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import type { Contest } from '@/features/contests/api';
import { useClarifications } from '@/features/contests/clarifications';
import { renderClarificationMarkdown } from '@/features/contests/markdown';
import {
  registerIndexedMarkdownPreview,
  registerMarkdownPreview,
} from '../../components/markdownPreview';
import { layoutConfig } from '../../layout/layout';
import { formatDate, sequenceLabel } from './presentation';

const { contest } = defineProps<{ contest: Contest }>();
const router = useRouter();
const {
  threadId,
  creating,
  status,
  problemSeq,
  title,
  content,
  problem,
  sending,
  sendError,
  list,
  detail: detailRequest,
  lineup,
  canCompose,
  canReply,
  listTarget,
  filter,
  send,
} = useClarifications(() => contest);
const {
  data: detail,
  loading: detailLoading,
  failure: detailFailure,
  reload: reloadDetail,
} = detailRequest;
const { data: threads, loading: listLoading, failure: listFailure, reload: reloadList } = list;
const messages = computed(() => detail.value?.messages ?? []);
const loading = computed(() => detailLoading.value && !detail.value);
const statuses = [
  { label: '待回复', value: 0 },
  { label: '已回复', value: 1 },
  { label: '已关闭', value: 2 },
];
const problemOptions = computed(
  () =>
    lineup.data.value?.map((row) => ({
      seq: row.display_seq,
      label: `${sequenceLabel(row.display_seq)}. ${row.title}`,
    })) ?? [],
);
registerIndexedMarkdownPreview('contest-clarification-message', renderClarificationMarkdown);
registerMarkdownPreview('contest-clarification-editor', renderClarificationMarkdown);

const messageContainer = ref<HTMLElement>();
watch(
  () => messages.value.at(-1)?.id,
  async () => {
    await nextTick();
    if (messageContainer.value)
      messageContainer.value.scrollTop = messageContainer.value.scrollHeight;
  },
);

function closeModal() {
  void router.push(listTarget.value);
}

function formatTime(time: string) {
  const date = new Date(time);
  const today = date.toDateString() === new Date().toDateString();
  const local = date.toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  });
  return today
    ? local
    : `${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')} ${local}`;
}
</script>

<template>
  <div
    v-if="threadId !== undefined || creating"
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 backdrop-blur-sm p-4"
    @click.self="closeModal"
    role="dialog"
    aria-modal="true"
    aria-label="答疑解惑"
  >
    <div
      class="w-full max-w-5xl h-[85vh] flex flex-col bg-gray-50 dark:bg-gray-900 rounded-lg shadow-2xl border border-gray-200 dark:border-gray-700 overflow-hidden relative animate-fade-in-up"
    >
      <!-- 顶部标题 -->
      <div
        class="bg-white dark:bg-gray-800 p-4 border-b border-gray-200 dark:border-gray-700 flex justify-between items-center shadow-sm z-10"
      >
        <div>
          <h2 class="text-lg font-semibold text-gray-800 dark:text-white flex items-center gap-2">
            <svg
              xmlns="http://www.w3.org/2000/svg"
              class="h-5 w-5 text-blue-500"
              viewBox="0 0 20 20"
              fill="currentColor"
            >
              <path
                fill-rule="evenodd"
                d="M18 10c0 3.866-3.582 7-8 7a8.841 8.841 0 01-4.083-.98L2 17l1.338-3.123C2.493 12.767 2 11.434 2 10c0-3.866 3.582-7 8-7s8 3.134 8 7zM7 9H5v2h2V9zm8 0h-2v2h2V9zM9 9h2v2H9V9z"
                clip-rule="evenodd"
              />
            </svg>
            {{ detail?.thread.title ?? '答疑解惑' }}
          </h2>
          <p class="text-xs text-gray-500 dark:text-gray-400 mt-1">
            管理员无法为您提供解题思路或判断结果。如果您认为题目存在排版错误或表述歧义，请在此处清晰描述。
          </p>
        </div>
        <div class="flex items-center gap-3">
          <div
            class="text-xs px-2 py-1 bg-blue-100 text-blue-600 rounded-full dark:bg-blue-900 dark:text-blue-300"
          >
            {{ messages.length }} 条消息
          </div>
          <button
            @click="closeModal"
            aria-label="关闭答疑"
            class="text-gray-400 hover:text-gray-600 dark:hover:text-gray-200 transition-colors p-1 rounded-full hover:bg-gray-100 dark:hover:bg-gray-700"
          >
            <svg
              xmlns="http://www.w3.org/2000/svg"
              class="h-6 w-6"
              fill="none"
              viewBox="0 0 24 24"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                stroke-width="2"
                d="M6 18L18 6M6 6l12 12"
              />
            </svg>
          </button>
        </div>
      </div>

      <!-- 消息列表区域 -->
      <div
        class="flex-1 overflow-y-auto p-4 space-y-6 scroll-smooth bg-gray-50 dark:bg-gray-900"
        ref="messageContainer"
      >
        <div v-if="loading" class="flex justify-center py-4">
          <span class="loading loading-spinner loading-md text-blue-500"></span>
        </div>

        <p v-else-if="detailFailure || (threadId !== undefined && !detail)" role="alert">
          {{ detailFailure?.message ?? '答疑会话不存在。' }}
          <Button
            v-if="detailFailure && ![401, 403, 404].includes(detailFailure.status ?? 0)"
            label="重试"
            text
            @click="reloadDetail()"
          />
        </p>
        <div
          v-else-if="messages.length === 0"
          class="flex flex-col items-center justify-center h-full text-gray-400"
        >
          <svg
            xmlns="http://www.w3.org/2000/svg"
            class="h-16 w-16 mb-2 opacity-20"
            fill="none"
            viewBox="0 0 24 24"
            stroke="currentColor"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="2"
              d="M8 12h.01M12 12h.01M16 12h.01M21 12c0 4.418-4.03 8-9 8a9.863 9.863 0 01-4.255-.949L3 20l1.395-3.72C3.512 15.042 3 13.574 3 12c0-4.418 4.03-8 9-8s9 3.582 9 8z"
            />
          </svg>
          <p>暂无消息，有问题请提问</p>
        </div>

        <template v-else>
          <div
            v-for="msg in messages"
            :key="msg.id"
            class="flex w-full group"
            :class="!msg.is_from_admin ? 'justify-end' : 'justify-start'"
          >
            <!-- 管理员头像 (左侧) -->
            <div v-if="msg.is_from_admin" class="flex-shrink-0 mr-3 self-start pt-1">
              <div
                class="w-10 h-10 rounded-full bg-gray-100 flex items-center justify-center border border-gray-200 dark:bg-gray-800 dark:border-gray-700 shadow-sm"
              >
                <svg
                  xmlns="http://www.w3.org/2000/svg"
                  class="h-6 w-6 text-gray-400"
                  viewBox="0 0 20 20"
                  fill="currentColor"
                >
                  <path
                    fill-rule="evenodd"
                    d="M10 9a3 3 0 100-6 3 3 0 000 6zm-7 9a7 7 0 1114 0H3z"
                    clip-rule="evenodd"
                  />
                </svg>
              </div>
            </div>

            <!-- 消息气泡 -->
            <div class="flex flex-col max-w-[85%] md:max-w-[75%]">
              <!-- 发送者名字和时间 -->
              <div
                class="text-xs text-gray-400 mb-1 px-1 flex items-center gap-2"
                :class="!msg.is_from_admin ? 'flex-row-reverse' : 'flex-row'"
              >
                <span class="font-medium text-gray-600 dark:text-gray-300">{{
                  !msg.is_from_admin ? '我' : '管理员'
                }}</span>
                <span>{{ formatTime(msg.created_at) }}</span>
              </div>

              <!-- 内容 -->
              <div
                class="rounded-2xl shadow-sm overflow-hidden border transition-all duration-200"
                :class="[
                  !msg.is_from_admin
                    ? 'bg-blue-50 border-blue-100 dark:bg-blue-900/20 dark:border-blue-800 rounded-tr-none'
                    : 'bg-white border-gray-100 dark:bg-gray-800 dark:border-gray-700 rounded-tl-none',
                ]"
              >
                <div class="px-4 py-2">
                  <MdPreview
                    :id="`contest-clarification-message-${msg.id}`"
                    no-mermaid
                    no-katex
                    no-highlight
                    :modelValue="msg.content"
                    :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
                    class="!bg-transparent"
                  />
                </div>
              </div>
            </div>

            <!-- 用户头像 (右侧) -->
            <div v-if="!msg.is_from_admin" class="flex-shrink-0 ml-3 self-start pt-1">
              <div
                class="w-10 h-10 rounded-full bg-blue-100 flex items-center justify-center border border-blue-200 dark:bg-blue-900 dark:border-blue-700 shadow-sm"
              >
                <span class="text-xs font-bold text-blue-600 dark:text-blue-300">Me</span>
              </div>
            </div>
          </div>
        </template>
      </div>

      <!-- 输入框区域 -->
      <div
        v-if="creating ? canCompose : canReply"
        class="bg-white dark:bg-gray-800 p-4 border-t border-gray-200 dark:border-gray-700 shadow-[0_-4px_6px_-1px_rgba(0,0,0,0.05)] z-20"
      >
        <div class="flex flex-col gap-3">
          <div v-if="creating" class="flex flex-wrap items-center gap-3">
            <InputText
              v-model="title"
              placeholder="答疑标题"
              aria-label="答疑标题"
              maxlength="128"
              required
            />
            <Select
              v-model="problem"
              :options="problemOptions"
              option-label="label"
              option-value="seq"
              placeholder="关联赛题（可选）"
              aria-label="关联赛题"
              show-clear
            />
          </div>
          <div
            class="w-full relative rounded-xl overflow-hidden border border-gray-300 dark:border-gray-600 focus-within:ring-2 focus-within:ring-blue-500 focus-within:border-transparent transition-all"
          >
            <MdEditor
              v-model="content"
              id="contest-clarification-editor"
              no-mermaid
              no-katex
              no-highlight
              :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
              class="!h-[150px] !border-none"
              :toolbars="[
                'bold',
                'underline',
                'italic',
                '-',
                'title',
                'strikeThrough',
                'sub',
                'sup',
                'quote',
                'unorderedList',
                'orderedList',
                'task',
                '-',
                'codeRow',
                'code',
                'link',
                'table',
                'mermaid',
                'katex',
                '-',
                'revoke',
                'next',
                'save',
                '=',
                'pageFullscreen',
                'fullscreen',
                'preview',
                'htmlPreview',
                'catalog',
                'github',
              ]"
              placeholder="请输入您的问题... (支持 Markdown)"
            />
          </div>
          <p v-if="sendError" role="alert">{{ sendError }}</p>
          <div class="flex justify-end">
            <button
              @click="send"
              :disabled="!content.trim() || (creating && !title.trim()) || sending"
              class="h-10 px-6 bg-blue-600 hover:bg-blue-700 text-white rounded-lg font-medium text-sm transition-all shadow-md hover:shadow-lg disabled:opacity-50 disabled:cursor-not-allowed flex items-center justify-center min-w-[100px] active:scale-95"
            >
              <span v-if="sending" class="animate-spin mr-2">
                <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24">
                  <circle
                    class="opacity-25"
                    cx="12"
                    cy="12"
                    r="10"
                    stroke="currentColor"
                    stroke-width="4"
                  ></circle>
                  <path
                    class="opacity-75"
                    fill="currentColor"
                    d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                  ></path>
                </svg>
              </span>
              {{ sending ? '发送中' : creating ? '提交问题' : '发送消息' }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
  <div v-else>
    <div class="flex flex-wrap items-center justify-between gap-3">
      <h2 class="text-lg font-medium">答疑解惑</h2>
      <div class="flex flex-wrap items-center gap-2">
        <Select
          :model-value="status"
          :options="statuses"
          option-label="label"
          option-value="value"
          placeholder="状态"
          aria-label="状态"
          show-clear
          @update:model-value="filter('status', $event)"
        />
        <Select
          :model-value="problemSeq"
          :options="problemOptions"
          option-label="label"
          option-value="seq"
          placeholder="赛题"
          aria-label="赛题"
          show-clear
          @update:model-value="filter('problem_seq', $event)"
        />
        <Button
          v-if="canCompose"
          label="新建答疑"
          @click="router.push({ ...listTarget, query: { ...listTarget.query, compose: '1' } })"
        />
      </div>
    </div>
    <p v-if="listFailure" role="alert">
      {{ listFailure.message }} <Button label="重试" text @click="reloadList()" />
    </p>
    <DataTable :value="threads ?? []" :loading="listLoading" stripedRows>
      <template #empty><span v-if="!listLoading && !listFailure">暂无答疑</span></template>
      <Column field="title" header="标题">
        <template #body="{ data }">
          <RouterLink
            class="text-blue-400 hover:text-blue-600"
            :to="{
              name: 'Clarification',
              params: { contestId: contest.id, threadId: data.id },
              query: listTarget.query,
            }"
            >{{ data.title }}</RouterLink
          >
        </template>
      </Column>
      <Column field="status" header="状态"
        ><template #body="{ data }">{{ statuses[data.status]?.label }}</template></Column
      >
      <Column field="user_unread_count" header="未读" />
      <Column field="last_message_at" header="最后回复">
        <template #body="{ data }">{{ formatDate(data.last_message_at) }}</template>
      </Column>
    </DataTable>
  </div>
</template>
<style scoped>
@keyframes fadeInUp {
  from {
    opacity: 0;
    transform: translate3d(0, 20px, 0);
  }

  to {
    opacity: 1;
    transform: translate3d(0, 0, 0);
  }
}

.animate-fade-in-up {
  animation: fadeInUp 0.3s ease-out forwards;
}

/* 自定义滚动条样式 */
.overflow-y-auto::-webkit-scrollbar {
  width: 6px;
}

.overflow-y-auto::-webkit-scrollbar-track {
  background: transparent;
}

.overflow-y-auto::-webkit-scrollbar-thumb {
  background-color: rgba(156, 163, 175, 0.5);
  border-radius: 3px;
}

.overflow-y-auto::-webkit-scrollbar-thumb:hover {
  background-color: rgba(156, 163, 175, 0.8);
}

/* 调整 MdPreview 在气泡中的样式 */
:deep(.md-editor-preview-wrapper) {
  padding: 0;
}

:deep(.md-editor-preview) {
  font-size: 0.875rem;
  /* text-sm */
  line-height: 1.6;
  color: inherit;
}
</style>
