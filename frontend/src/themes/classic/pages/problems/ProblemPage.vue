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
import { onScopeDispose, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import { MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/preview.css';
import Button from 'primevue/button';
import ProgressSpinner from 'primevue/progressspinner';
import Tag from 'primevue/tag';
import { tagColor } from '@/features/problems/catalog';
import { useProblemDetails } from '@/features/problems/detail';
import AccessDenied from '../../components/AccessDenied.vue';
import ProblemSubmission from './ProblemSubmission.vue';
import { layoutConfig } from '../../layout/layout';

const { problem, loading, error, loadProblem, refreshCounts } = useProblemDetails();
const copied = ref(false);
let copyTimer: number | undefined;
let copyRequest = 0;

function clearCopyStatus() {
  window.clearTimeout(copyTimer);
  copied.value = false;
  copyRequest += 1;
}

watch(problem, clearCopyStatus);
onScopeDispose(clearCopyStatus);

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

function formatTime(value: number) {
  return value % 1000 === 0 ? `${value / 1000} S` : `${(value / 1000).toFixed(3)} S`;
}

async function copySample(value: string) {
  clearCopyStatus();
  const request = copyRequest;
  try {
    await navigator.clipboard.writeText(value);
    if (request !== copyRequest) return;
    copied.value = true;
    copyTimer = window.setTimeout(clearCopyStatus, 1500);
  } catch {
    if (request === copyRequest) clearCopyStatus();
  }
}
</script>

<template>
  <div v-if="loading" class="flex flex-col items-center justify-center h-screen">
    <ProgressSpinner
      style="width: 50px; height: 50px"
      strokeWidth="8"
      fill="transparent"
      animationDuration=".5s"
      aria-label="加载题目"
    />
    <span class="mt-2 text-gray-500">加载数据中...</span>
  </div>
  <div v-else class="w-full">
    <AccessDenied
      v-if="error === 'forbidden'"
      message="您没有权限查看此题目, 可能是题目未开放"
      btn-label="返回题库"
      btn-to="/problems"
      btn-icon="pi pi-book"
    />
    <div
      v-else-if="error"
      class="flex flex-col items-center justify-center min-h-[20rem] gap-3"
      role="alert"
    >
      <h1>{{ error === 'not-found' ? '题目不存在' : '题目暂时无法加载' }}</h1>
      <p>{{ error === 'failed' ? '请检查网络后重试。' : '请返回题库继续浏览。' }}</p>
      <div class="flex flex-wrap justify-center gap-3">
        <Button v-if="error === 'failed'" label="重试" severity="secondary" @click="loadProblem" />
        <RouterLink class="p-button p-button-secondary" to="/problems">返回题库</RouterLink>
      </div>
    </div>
    <div v-else-if="problem" class="w-full h-full flex flex-col items-start">
      <div class="w-[70%] p-4 shadow-lg bg-white dark:bg-gray-800 max-[767px]:w-full">
        <h1 class="text-3xl font-bold mb-4">{{ problem.title }}</h1>
        <div class="mb-4 flex items-center max-[767px]:flex-wrap">
          <Tag class="mr-2" severity="info">题目ID: {{ problem.display_id ?? problem.id }}</Tag>
          <Tag class="mr-2" severity="success"
            >时间限制: {{ formatTime(problem.time_limit_ms) }}</Tag
          >
          <Tag class="mr-2" severity="danger">空间限制: {{ problem.memory_limit_mb }}MiB</Tag>
          <Tag class="mr-2" severity="info">判题模式: {{ judgeModeLabel(problem.judge_mode) }}</Tag>
          <Tag class="mr-2" severity="info">测试点模式: {{ problem.judge_case_mode }}</Tag>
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
            class="flex items-start p-4 pb-0 pt-0 rounded max-[767px]:flex-col max-[767px]:gap-4"
          >
            <!-- 输入样例 -->
            <div class="flex-1 min-w-0 max-[767px]:w-full">
              <div class="flex items-center justify-between mb-1">
                <span class="text-sm text-gray-500 font-bold">输入样例 #{{ index + 1 }}</span>
                <Button
                  icon="pi pi-copy"
                  class="p-button-text"
                  aria-label="复制输入样例"
                  @click="copySample(example.input)"
                />
              </div>
              <pre class="p-3 bg-gray-100 dark:bg-black rounded-md border overflow-x-auto">{{
                example.input
              }}</pre>
            </div>

            <!-- 输出样例 -->
            <div class="flex-1 ml-4 min-w-0 max-[767px]:ml-0 max-[767px]:w-full">
              <div class="flex items-center justify-between mb-1">
                <span class="text-sm text-gray-500 font-bold">输出样例 #{{ index + 1 }}</span>
                <Button
                  icon="pi pi-copy"
                  class="p-button-text"
                  aria-label="复制输出样例"
                  @click="copySample(example.output)"
                />
              </div>
              <pre class="p-3 bg-gray-100 dark:bg-black rounded-md border overflow-x-auto">{{
                example.output
              }}</pre>
            </div>
          </div>
          <p v-if="!problem.examples.length" class="text-gray-500">暂无样例。</p>
          <p v-if="copied" class="text-sm text-green-600" role="status">已复制样例。</p>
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
        class="fixed top-22 right-10 w-[25%] h-auto max-[767px]:static max-[767px]:w-full max-[767px]:mt-4"
      >
        <div class="p-4 bg-white dark:bg-gray-800 shadow-lg">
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
            <span class="text-blue-500 font-semibold">
              {{
                (problem.submission_count > 0
                  ? (problem.ac_count / problem.submission_count) * 100
                  : 0
                ).toFixed(1)
              }}%
            </span>
          </div>
          <ProblemSubmission :key="problem.id" :problem="problem" @settled="refreshCounts" />
        </div>
        <!-- 题目标签区域 -->
        <div
          v-if="problem.tags.length > 0"
          class="card mt-4 mb-4 p-4 bg-white dark:bg-gray-800 shadow-md rounded-none"
        >
          <h3 class="text-lg font-semibold mb-3 text-gray-700 dark:text-gray-200">当前题目标签</h3>
          <div class="flex flex-wrap gap-2">
            <template v-for="tag in problem.tags" :key="tag.id">
              <span
                :style="{ backgroundColor: tagColor(tag) }"
                class="inline-flex items-center text-sm font-bold rounded px-3 py-1 text-white shadow-sm transition-colors hover:brightness-110 max-w-full truncate"
              >
                {{ tag.name }}
              </span>
            </template>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
