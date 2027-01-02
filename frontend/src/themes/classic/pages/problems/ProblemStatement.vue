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
  <div
    class="mx-auto grid w-full max-w-[1440px] grid-cols-1 items-start gap-6 lg:grid-cols-[minmax(0,1fr)_23rem] xl:grid-cols-[minmax(0,1fr)_26rem] 2xl:grid-cols-[minmax(0,1fr)_28rem]"
  >
    <div
      class="min-w-0 w-full rounded-none border border-surface-200 bg-surface-0 p-5 shadow-sm dark:border-surface-700 dark:bg-surface-900 lg:p-7"
    >
      <h1 class="mb-4 text-2xl font-bold text-surface-900 dark:text-surface-0 lg:text-3xl">
        {{ problem.title }}
      </h1>
      <div class="mb-6 flex flex-wrap items-center gap-2">
        <Tag severity="info">题目ID: {{ problem.display_id ?? problem.id }}</Tag>
        <Tag severity="success">时间限制: {{ formatTime(problem.time_limit_ms) }}</Tag>
        <Tag severity="danger">空间限制: {{ problem.memory_limit_mb }}MiB</Tag>
        <Tag v-if="problem.judge_mode" severity="info">
          判题模式: {{ judgeModeLabel(problem.judge_mode) }}
        </Tag>
        <Tag severity="warn">类型: ACM</Tag>
      </div>
      <div class="mb-6">
        <h2 class="mb-2 text-xl font-semibold text-blue-500">题目描述</h2>
        <div class="min-w-0 overflow-x-auto">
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
      <div class="mb-6">
        <h2 class="mb-2 text-xl font-semibold text-blue-500">输入格式</h2>
        <div class="min-w-0 overflow-x-auto">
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
      <div class="mb-6">
        <h2 class="mb-2 text-xl font-semibold text-blue-500">输出格式</h2>
        <div class="min-w-0 overflow-x-auto">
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
      <div class="mb-6">
        <!-- 输入输出样例 标题 -->
        <h2 class="mb-3 text-xl font-semibold text-blue-500">输入输出样例</h2>

        <div
          v-for="(example, index) in problem.examples"
          :key="index"
          class="mb-4 grid grid-cols-1 gap-4 md:grid-cols-2"
        >
          <!-- 输入样例 -->
          <div class="min-w-0">
            <div class="mb-1 flex items-center justify-between">
              <span class="text-sm font-bold text-muted-color">输入样例 #{{ index + 1 }}</span>
              <Button
                icon="pi pi-copy"
                class="p-button-text"
                aria-label="复制输入样例"
                @click="copySample(example.input)"
              />
            </div>
            <pre
              class="overflow-x-auto rounded-none border border-surface-200 bg-surface-50 p-3 font-mono text-sm dark:border-surface-700 dark:bg-surface-950"
              >{{ example.input }}</pre>
          </div>

          <!-- 输出样例 -->
          <div class="min-w-0">
            <div class="mb-1 flex items-center justify-between">
              <span class="text-sm font-bold text-muted-color">输出样例 #{{ index + 1 }}</span>
              <Button
                icon="pi pi-copy"
                class="p-button-text"
                aria-label="复制输出样例"
                @click="copySample(example.output)"
              />
            </div>
            <pre
              class="overflow-x-auto rounded-none border border-surface-200 bg-surface-50 p-3 font-mono text-sm dark:border-surface-700 dark:bg-surface-950"
              >{{ example.output }}</pre>
          </div>
        </div>
        <p v-if="!problem.examples.length" class="text-muted-color">暂无样例。</p>
      </div>
      <div v-if="problem.hint" class="mb-2">
        <h2 class="mb-2 text-xl font-semibold text-blue-500">提示</h2>
        <div class="min-w-0 overflow-x-auto">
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
    </div>
    <aside
      class="min-w-0 w-full space-y-4 lg:sticky lg:top-22 max-h-[calc(100vh-5.5rem)] max-lg:max-h-none lg:overflow-y-auto"
    >
      <div
        class="rounded-none border border-surface-200 bg-surface-0 p-4 shadow-sm dark:border-surface-700 dark:bg-surface-900"
      >
        <dl class="mb-3 flex items-center justify-between gap-2">
          <dt class="shrink-0 font-semibold text-muted-color">出题人</dt>
          <dd class="min-w-0 break-words text-right text-surface-900 dark:text-surface-0">
            {{ problem.creator_nickname?.trim() || problem.creator_username?.trim() || '—' }}
          </dd>
        </dl>
        <!-- 统计信息组 -->
        <div class="mb-3 flex items-center justify-between">
          <span class="font-semibold text-muted-color">提交总数</span>
          <span class="font-semibold text-surface-900 tabular-nums dark:text-surface-0">{{
            problem.submission_count
          }}</span>
        </div>
        <div class="mb-3 flex items-center justify-between">
          <span class="font-semibold text-muted-color">正确提交</span>
          <span class="font-semibold text-green-500 tabular-nums">{{ problem.ac_count }}</span>
        </div>
        <div class="mb-3 flex items-center justify-between">
          <span class="font-semibold text-muted-color">通过率</span>
          <span
            v-if="problem.submission_count != null && problem.ac_count != null"
            class="font-semibold text-blue-500 tabular-nums"
          >
            {{
              (problem.submission_count > 0
                ? (problem.ac_count / problem.submission_count) * 100
                : 0
              ).toFixed(1)
            }}%
          </span>
        </div>
        <div class="mb-5 flex items-center justify-between">
          <span class="font-semibold text-muted-color">是否AC</span>
          <span class="font-semibold text-green-500" aria-label="当前用户是否AC">{{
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
        class="rounded-none border border-surface-200 bg-surface-0 p-4 shadow-sm dark:border-surface-700 dark:bg-surface-900"
      >
        <h3 class="mb-3 text-base font-semibold text-surface-900 dark:text-surface-0">
          当前题目标签
        </h3>
        <div class="flex flex-wrap gap-2">
          <template v-for="tag in problem.tags" :key="tag.id">
            <span
              :style="{ backgroundColor: tagColor(tag) }"
              class="inline-flex max-w-full items-center truncate rounded px-3 py-1 text-sm font-bold text-white shadow-sm"
            >
              {{ tag.name }}
            </span>
          </template>
        </div>
      </div>
      <VerdictStatisticsCard
        v-if="statisticsVisible"
        ref="statisticsCard"
        class="!rounded-none border border-surface-200 !bg-surface-0 !shadow-sm dark:border-surface-700 dark:!bg-surface-900"
        :statistics="statistics"
        closable
        @close="setStatisticsVisible(false)"
      />
      <Button
        v-else
        ref="showStatisticsButton"
        icon="pi pi-chart-bar"
        label="显示提交统计"
        size="small"
        severity="secondary"
        @click="setStatisticsVisible(true)"
      />
    </aside>
  </div>
</template>
