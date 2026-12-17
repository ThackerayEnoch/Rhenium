<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import Button from 'primevue/button';
import Tag from 'primevue/tag';
import { ApiError } from '@/api/errors';
import { getProblem, type ProblemDetail } from '@/features/problems/api';
import { renderProblemMarkdown } from '@/features/problems/markdown';
import LoadingState from '@/shared/LoadingState.vue';

const route = useRoute();
const problem = ref<ProblemDetail | null>(null);
const loading = ref(true);
const error = ref<'not-found' | 'forbidden' | 'failed' | null>(null);
const copied = ref<string | null>(null);
let requestVersion = 0;

const problemId = computed(() => {
  const value = Number(route.params.problemId);
  return Number.isSafeInteger(value) && value > 0 ? value : null;
});

function formatTime(value: number) {
  return value % 1000 === 0 ? `${value / 1000} s` : `${(value / 1000).toFixed(3)} s`;
}

function render(source: string | null | undefined) {
  return renderProblemMarkdown(source);
}

async function copySample(value: string, label: string) {
  try {
    await navigator.clipboard.writeText(value);
    copied.value = label;
    window.setTimeout(() => {
      if (copied.value === label) copied.value = null;
    }, 1500);
  } catch {
    copied.value = null;
  }
}

async function loadProblem() {
  const version = ++requestVersion;
  problem.value = null;
  error.value = null;
  loading.value = true;
  if (!problemId.value) {
    error.value = 'not-found';
    loading.value = false;
    return;
  }
  try {
    const result = await getProblem(problemId.value);
    if (version === requestVersion) problem.value = result;
  } catch (reason) {
    if (version !== requestVersion) return;
    if (reason instanceof ApiError && reason.status === 403) error.value = 'forbidden';
    else if (reason instanceof ApiError && reason.status === 404) error.value = 'not-found';
    else error.value = 'failed';
  } finally {
    if (version === requestVersion) loading.value = false;
  }
}

watch(
  () => route.params.problemId,
  () => void loadProblem(),
  { immediate: true },
);
</script>

<template>
  <section class="w-full" aria-labelledby="problem-title">
    <LoadingState v-if="loading" />
    <div
      v-else-if="error"
      class="flex flex-col items-center justify-center min-h-[20rem] gap-3"
      role="alert"
    >
      <h1>
        {{
          error === 'forbidden'
            ? '无权查看此题目'
            : error === 'not-found'
              ? '题目不存在'
              : '题目暂时无法加载'
        }}
      </h1>
      <p>{{ error === 'failed' ? '请检查网络后重试。' : '请返回题库继续浏览。' }}</p>
      <div class="flex flex-wrap justify-center gap-3">
        <Button v-if="error === 'failed'" label="重试" severity="secondary" @click="loadProblem" />
        <RouterLink class="p-button p-button-secondary" to="/problems">返回题库</RouterLink>
      </div>
    </div>
    <div v-else-if="problem" class="w-full h-full flex flex-col items-start">
      <article class="w-[70%] p-4 shadow-lg bg-white dark:bg-gray-800 max-[767px]:w-full">
        <h1 id="problem-title" class="text-3xl font-bold mb-4">{{ problem.title }}</h1>
        <div class="mb-4 flex items-center flex-wrap gap-2">
          <Tag severity="info">题目ID: {{ problem.display_id ?? problem.id }}</Tag>
          <Tag severity="success">时间限制: {{ formatTime(problem.time_limit_ms) }}</Tag>
          <Tag severity="danger">空间限制: {{ problem.memory_limit_mb }}MiB</Tag>
          <Tag severity="warn">判题模式: {{ problem.judge_mode }}</Tag>
          <Tag severity="info">测试点模式: {{ problem.judge_case_mode }}</Tag>
        </div>
        <div v-if="problem.description" class="mb-4">
          <h2 class="text-xl font-semibold mb-2 text-blue-500">题目描述</h2>
          <div
            class="prose prose-slate ml-4 max-w-none dark:prose-invert"
            v-html="render(problem.description)"
          />
        </div>
        <div v-if="problem.input_desc" class="mb-4">
          <h2 class="text-xl font-semibold mb-2 text-blue-500">输入格式</h2>
          <div
            class="prose prose-slate ml-4 max-w-none dark:prose-invert"
            v-html="render(problem.input_desc)"
          />
        </div>
        <div v-if="problem.output_desc" class="mb-4">
          <h2 class="text-xl font-semibold mb-2 text-blue-500">输出格式</h2>
          <div
            class="prose prose-slate ml-4 max-w-none dark:prose-invert"
            v-html="render(problem.output_desc)"
          />
        </div>
        <div class="mb-4">
          <h2 class="text-xl font-semibold mb-2 text-blue-500">输入输出样例</h2>
          <div v-if="problem.examples.length" class="space-y-4">
            <div
              v-for="(example, index) in problem.examples"
              :key="`${index}-${example.input}`"
              class="flex items-start p-4 pb-0 pt-0 rounded max-[767px]:flex-col max-[767px]:gap-4"
            >
              <div class="flex-1 min-w-0 w-full">
                <div class="flex items-center justify-between mb-1">
                  <span class="text-sm text-gray-500 font-bold">输入样例 #{{ index + 1 }}</span
                  ><Button
                    icon="pi pi-copy"
                    text
                    aria-label="复制输入样例"
                    @click="copySample(example.input, `input-${index}`)"
                  />
                </div>
                <pre
                  class="overflow-auto whitespace-pre-wrap rounded-md border border-surface bg-surface-100 p-3 dark:bg-surface-950"
                  >{{ example.input }}</pre>
              </div>
              <div class="flex-1 min-w-0 w-full ml-4 max-[767px]:ml-0">
                <div class="flex items-center justify-between mb-1">
                  <span class="text-sm text-gray-500 font-bold">输出样例 #{{ index + 1 }}</span
                  ><Button
                    icon="pi pi-copy"
                    text
                    aria-label="复制输出样例"
                    @click="copySample(example.output, `output-${index}`)"
                  />
                </div>
                <pre
                  class="overflow-auto whitespace-pre-wrap rounded-md border border-surface bg-surface-100 p-3 dark:bg-surface-950"
                  >{{ example.output }}</pre>
              </div>
            </div>
          </div>
          <p v-else class="text-gray-500">暂无样例。</p>
          <p v-if="copied" class="text-sm text-green-600" role="status">已复制样例。</p>
        </div>
        <div v-if="problem.hint" class="mb-4">
          <h2 class="text-xl font-semibold mb-2 text-blue-500">提示</h2>
          <div
            class="prose prose-slate ml-4 max-w-none dark:prose-invert"
            v-html="render(problem.hint)"
          />
        </div>
      </article>
      <div
        class="fixed top-22 right-10 w-[25%] h-auto max-[767px]:static max-[767px]:w-full max-[767px]:mt-4"
      >
        <div class="p-4 bg-white dark:bg-gray-800 shadow-lg">
          <div class="flex justify-between items-center mb-4">
            <span class="text-gray-600 font-semibold">提交总数</span
            ><span class="font-semibold">{{ problem.submission_count }}</span>
          </div>
          <div class="flex justify-between items-center mb-4">
            <span class="text-gray-600 font-semibold">正确提交</span
            ><span class="text-green-500 font-semibold">{{ problem.ac_count }}</span>
          </div>
          <div class="flex justify-between items-center mb-4">
            <span class="text-gray-600 font-semibold">通过率</span
            ><span class="text-blue-500 font-semibold">{{
              problem.submission_count
                ? `${((problem.ac_count / problem.submission_count) * 100).toFixed(1)}%`
                : '0%'
            }}</span>
          </div>
          <div class="flex justify-between items-center mb-4">
            <span class="text-gray-600 font-semibold">时间限制</span
            ><span class="font-semibold">{{ formatTime(problem.time_limit_ms) }}</span>
          </div>
          <div class="flex justify-between items-center mb-6">
            <span class="text-gray-600 font-semibold">空间限制</span
            ><span class="font-semibold">{{ problem.memory_limit_mb }}MiB</span>
          </div>
        </div>
        <div class="card mt-4 mb-4 p-4 bg-white dark:bg-gray-800 shadow-md rounded-none">
          <h3 class="text-lg font-semibold mb-3 text-gray-700 dark:text-gray-200">当前题目标签</h3>
          <div class="flex flex-wrap gap-2">
            <span
              v-for="tag in problem.tags"
              :key="tag.id"
              class="inline-flex items-center rounded px-3 py-1 text-sm font-bold text-white shadow-sm"
              :style="{
                backgroundColor:
                  tag.color && /^#[0-9a-f]{6}$/i.test(tag.color) ? tag.color : '#64748b',
              }"
              >{{ tag.name }}</span
            >
            <span v-if="problem.tags.length === 0">—</span>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
