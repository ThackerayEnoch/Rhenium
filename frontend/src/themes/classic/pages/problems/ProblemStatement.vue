<script lang="ts">
import { renderProblemMarkdown } from '@/features/problems/markdown';
import { registerMarkdownPreview } from '../../components/markdownPreview';

const previewIds = {
  description: 'problem-preview-description',
  input: 'problem-preview-input',
  output: 'problem-preview-output',
  hint: 'problem-preview-hint',
};

for (const id of Object.values(previewIds)) registerMarkdownPreview(id, renderProblemMarkdown);
</script>

<script setup lang="ts">
import { nextTick, ref } from 'vue';
import { useNotify } from '@/shared/notify';
import { MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/preview.css';
import Button from 'primevue/button';
import Tag from 'primevue/tag';
import { tagColor } from '@/features/problems/catalog';
import { useProblemStatistics } from '@/features/problems/statistics';
import VerdictStatisticsCard from '../../components/VerdictStatisticsCard.vue';
import ProblemSubmission from './ProblemSubmission.vue';
import { layoutConfig } from '../../layout/layout';

import type { ProblemDetail } from '@/features/problems/api';
import type { Language } from '@/features/submissions/api';

type Statement = Pick<
  ProblemDetail,
  | 'id'
  | 'title'
  | 'description'
  | 'input_desc'
  | 'output_desc'
  | 'examples'
  | 'hint'
  | 'time_limit_ms'
  | 'memory_limit_mb'
  | 'display_id'
> &
  Partial<
    Pick<
      ProblemDetail,
      | 'judge_mode'
      | 'tags'
      | 'submission_count'
      | 'ac_count'
      | 'is_solved'
      | 'creator_nickname'
      | 'creator_username'
    >
  > & {
    languages: readonly Pick<Language, 'id' | 'name'>[];
    stack_limit_mb?: number;
    accepted?: boolean;
  };

const {
  problem,
  contestId,
  submitAllowed = true,
} = defineProps<{
  problem: Statement;
  contestId?: number;
  submitAllowed?: boolean;
}>();
const emit = defineEmits<{ settled: [problemId: number] }>();
const notify = useNotify();
const statisticsVisible = ref(true);
const statisticsCard = ref<InstanceType<typeof VerdictStatisticsCard>>();
const showStatisticsButton = ref<InstanceType<typeof Button>>();
const statistics = useProblemStatistics(
  () => problem.id,
  () => contestId,
  () => statisticsVisible.value,
);

async function setStatisticsVisible(visible: boolean) {
  statisticsVisible.value = visible;
  await nextTick();
  if (visible) statisticsCard.value?.focusClose();
  else showStatisticsButton.value?.$el.focus();
}

function judgeModeLabel(mode: string) {
  switch (mode) {
    case 'default':
      return '传统';
    case 'spj':
      return '特判';
    case 'interactive':
      return '交互';
    default:
      return '未知';
  }
}

function isSolved() {
  return problem.is_solved ?? problem.accepted ?? false;
}

function formatTime(value: number) {
  return value % 1000 === 0 ? `${value / 1000} S` : `${(value / 1000).toFixed(3)} S`;
}

async function copySample(value: string) {
  try {
    await navigator.clipboard.writeText(value);
    notify.success('已复制样例。');
  } catch {
    notify.error('复制样例失败。');
  }
}
</script>

<template>
  <div class="w-full h-full flex flex-col items-start">
    <div
      class="w-[70%] p-4 shadow-lg bg-white dark:bg-gray-800"
      :class="{ 'max-[767px]:w-full': contestId === undefined }"
    >
      <h1 class="text-3xl font-bold mb-4">{{ problem.title }}</h1>
      <div
        class="mb-4 flex items-center"
        :class="{ 'max-[767px]:flex-wrap': contestId === undefined }"
      >
        <Tag class="mr-2" severity="info">题目ID: {{ problem.display_id ?? problem.id }}</Tag>
        <Tag class="mr-2" severity="success">时间限制: {{ formatTime(problem.time_limit_ms) }}</Tag>
        <Tag class="mr-2" severity="danger">空间限制: {{ problem.memory_limit_mb }}MiB</Tag>
        <Tag v-if="problem.judge_mode" class="mr-2" severity="info">
          判题模式: {{ judgeModeLabel(problem.judge_mode) }}
        </Tag>
        <Tag class="mr-2" severity="danger">类型: ACM</Tag>
        <Tag
          v-if="contestId !== undefined && problem.stack_limit_mb != null"
          class="mr-2"
          severity="info"
        >
          栈限制: {{ problem.stack_limit_mb }}MiB
        </Tag>
      </div>
      <div class="mb-4">
        <h2 class="text-xl font-semibold mb-2 text-blue-500">题目描述</h2>
        <div>
          <MdPreview
            :id="previewIds.description"
            :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
            :model-value="problem.description ?? ''"
            no-mermaid
            no-katex
            no-highlight
          />
        </div>
      </div>
      <div class="mb-4">
        <h2 class="text-xl font-semibold mb-2 text-blue-500">输入格式</h2>
        <div>
          <MdPreview
            :id="previewIds.input"
            :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
            :model-value="problem.input_desc ?? ''"
            no-mermaid
            no-katex
            no-highlight
          />
        </div>
      </div>
      <div class="mb-4">
        <h2 class="text-xl font-semibold mb-2 text-blue-500">输出格式</h2>
        <div>
          <MdPreview
            :id="previewIds.output"
            :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
            :model-value="problem.output_desc ?? ''"
            no-mermaid
            no-katex
            no-highlight
          />
        </div>
      </div>
      <div class="mb-4">
        <!-- 输入输出样例 标题 -->
        <h2 class="text-xl font-semibold mb-2 text-blue-500">输入输出样例</h2>

        <div
          v-for="(example, index) in problem.examples"
          :key="index"
          class="flex items-start p-4 pb-0 pt-0 rounded"
          :class="{ 'max-[767px]:flex-col max-[767px]:gap-4': contestId === undefined }"
        >
          <!-- 输入样例 -->
          <div class="flex-1" :class="{ 'min-w-0 max-[767px]:w-full': contestId === undefined }">
            <div class="flex items-center justify-between mb-1">
              <span class="text-sm text-gray-500 font-bold">输入样例 #{{ index + 1 }}</span>
              <Button
                icon="pi pi-copy"
                class="p-button-text"
                aria-label="复制输入样例"
                @click="copySample(example.input)"
              />
            </div>
            <pre
              class="p-3 bg-gray-100 dark:bg-black rounded-md border"
              :class="{ 'overflow-x-auto': contestId === undefined }"
              >{{ example.input }}</pre>
          </div>

          <!-- 输出样例 -->
          <div
            class="flex-1 ml-4"
            :class="{ 'min-w-0 max-[767px]:ml-0 max-[767px]:w-full': contestId === undefined }"
          >
            <div class="flex items-center justify-between mb-1">
              <span class="text-sm text-gray-500 font-bold">输出样例 #{{ index + 1 }}</span>
              <Button
                icon="pi pi-copy"
                class="p-button-text"
                aria-label="复制输出样例"
                @click="copySample(example.output)"
              />
            </div>
            <pre
              class="p-3 bg-gray-100 dark:bg-black rounded-md border"
              :class="{ 'overflow-x-auto': contestId === undefined }"
              >{{ example.output }}</pre>
          </div>
        </div>
        <p v-if="!problem.examples.length" class="text-gray-500">暂无样例。</p>
      </div>
      <div v-if="problem.hint" class="mb-4">
        <h2 class="text-xl font-semibold mb-2 text-blue-500">提示</h2>
        <MdPreview
          :id="previewIds.hint"
          :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
          :model-value="problem.hint ?? ''"
          no-mermaid
          no-katex
          no-highlight
        />
      </div>
    </div>
    <div
      class="fixed top-22 right-10 w-[25%] max-h-[calc(100vh-5.5rem)] overflow-y-auto"
      :class="{
        'max-[767px]:static max-[767px]:w-full max-[767px]:max-h-none max-[767px]:mt-4':
          contestId === undefined,
      }"
    >
      <div class="p-4 bg-white dark:bg-gray-800 shadow-lg">
        <dl class="flex justify-between items-center gap-2 mb-4">
          <dt class="shrink-0 text-gray-600 dark:text-gray-300 font-semibold">出题人</dt>
          <dd class="min-w-0 break-words text-right text-gray-800 dark:text-gray-100">
            {{ problem.creator_nickname?.trim() || problem.creator_username?.trim() || '—' }}
          </dd>
        </dl>
        <!-- 统计信息组 -->
        <div class="flex justify-between items-center mb-4">
          <span class="text-gray-600 font-semibold font-medium">提交总数</span>
          <span class="text-gray-800 font-semibold">{{ problem.submission_count }}</span>
        </div>
        <div class="flex justify-between items-center mb-4">
          <span class="text-gray-600 font-semibold font-medium">正确提交</span>
          <span class="text-green-500 font-semibold">{{ problem.ac_count }}</span>
        </div>
        <div class="flex justify-between items-center mb-4">
          <span class="text-gray-600 font-semibold font-medium">通过率</span>
          <span
            v-if="problem.submission_count != null && problem.ac_count != null"
            class="text-blue-500 font-semibold"
          >
            {{
              (problem.submission_count > 0
                ? (problem.ac_count / problem.submission_count) * 100
                : 0
              ).toFixed(1)
            }}%
          </span>
        </div>
        <div class="flex justify-between items-center mb-6">
          <span class="text-gray-600 font-semibold font-medium">是否AC</span>
          <span class="text-green-500 font-semibold" aria-label="当前用户是否AC">{{
            isSolved() ? '✓' : ''
          }}</span>
        </div>
        <ProblemSubmission
          :key="problem.id"
          :problem="problem"
          :contest-id="contestId"
          :submit-allowed="submitAllowed"
          @settled="emit('settled', $event)"
        />
      </div>
      <!-- 题目标签区域 -->
      <div
        v-if="problem.tags?.length"
        class="card mt-4 mb-4 p-4 bg-white dark:bg-gray-800 shadow-md rounded-none"
      >
        <h3 class="text-lg font-semibold mb-3 text-gray-700 dark:text-gray-200">当前题目标签</h3>
        <div class="flex flex-wrap gap-2">
          <template v-for="tag in problem.tags" :key="tag.id">
            <span
              :style="{ backgroundColor: tagColor(tag) }"
              class="inline-flex items-center text-sm font-bold rounded px-3 py-1 text-white shadow-sm max-w-full truncate"
            >
              {{ tag.name }}
            </span>
          </template>
        </div>
      </div>
      <VerdictStatisticsCard
        v-if="statisticsVisible"
        ref="statisticsCard"
        class="my-4"
        :statistics="statistics"
        closable
        @close="setStatisticsVisible(false)"
      />
      <Button
        v-else
        ref="showStatisticsButton"
        class="my-4"
        icon="pi pi-chart-bar"
        label="显示提交统计"
        size="small"
        severity="secondary"
        @click="setStatisticsVisible(true)"
      />
    </div>
  </div>
</template>
