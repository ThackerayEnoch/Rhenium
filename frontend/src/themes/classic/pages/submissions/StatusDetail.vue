<script setup lang="ts">
import { computed, ref, watch, watchPostEffect } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import ProgressSpinner from 'primevue/progressspinner';
import { useToast } from 'primevue/usetoast';
import type { JudgeStatus } from '@/features/submissions/api';
import { useSubmissionLanguages } from '@/features/submissions/catalog';
import { useSubmissionDetail } from '@/features/submissions/detail';
import { formatLanguageName } from '@/features/submissions/languageDisplay';
import { isJudging } from '@/features/submissions/progress';
import AccessDenied from '../../components/AccessDenied.vue';
import {
  formatLength,
  formatMemory,
  formatTimeAgo,
  statusClassMap,
  statusMap,
  statusMapMin,
  testcaseClassMap,
} from './presentation';
import { highlight, prismLanguage } from './prism';

const { submission, problem, nickname, loading, failure, reload, pollFailed, retryProgress } =
  useSubmissionDetail();
const { languageName } = useSubmissionLanguages();
const toast = useToast();
const source = ref<HTMLElement>();
const problemTarget = computed(() => {
  const record = submission.value;
  if (!record || !problem.value) return undefined;
  if (record.contest_id == null)
    return { name: 'Problem', params: { problemId: record.problem_id } };
  return problem.value.contestSequence === undefined
    ? undefined
    : {
        name: 'ContestProblem',
        params: { contestId: record.contest_id, seq: problem.value.contestSequence },
      };
});
const problemLabel = computed(() => problem.value?.title || `P${submission.value?.problem_id}`);
const authorLabel = computed(() => nickname.value || String(submission.value?.user_id ?? ''));
function isAbnormal(status: JudgeStatus) {
  return status === -4 || status === 4 || status === 10;
}

const submissionLanguage = computed(() => {
  const record = submission.value;
  return record ? record.language_name || languageName(record.language_id) : '';
});
const highlightLanguage = computed(() => prismLanguage(submissionLanguage.value));

watch(failure, (outcome) => {
  if (outcome === 'forbidden') {
    toast.add({ severity: 'warn', summary: '提示', detail: '您没有权限查看此记录', life: 3000 });
  }
});
watchPostEffect(() => {
  if (source.value && submission.value?.can_view_code && submission.value.code) {
    highlight(source.value, submission.value.code, highlightLanguage.value);
  }
});
</script>

<template>
  <div v-if="loading" class="flex flex-col items-center justify-center h-screen">
    <ProgressSpinner
      style="width: 50px; height: 50px"
      strokeWidth="8"
      fill="transparent"
      animationDuration=".5s"
      aria-label="加载提交详情"
    />
    <span class="mt-2 text-gray-500">加载数据中...</span>
  </div>
  <AccessDenied
    v-else-if="failure === 'forbidden'"
    message="您没有权限查看此记录"
    btnLabel="返回提交列表"
    btnTo="/submissions"
    btnIcon="pi pi-book"
  />
  <div
    v-else-if="failure"
    class="flex flex-col items-center justify-center min-h-[20rem] gap-3"
    role="alert"
  >
    <h1>{{ failure === 'not-found' ? '提交记录不存在' : '提交记录暂时无法加载' }}</h1>
    <Button v-if="failure === 'failed'" label="重试" severity="secondary" @click="reload()" />
    <RouterLink to="/submissions" class="p-button p-button-secondary">返回提交列表</RouterLink>
  </div>
  <div v-else-if="submission" class="w-full min-h-screen p-6 flex flex-col mt-[-2.5rem]">
    <!-- Header -->
    <div
      class="text-white p-4 rounded-md shadow flex items-center"
      :class="statusClassMap[submission.status]"
    >
      <div class="ml-2 mr-4">
        <svg
          v-if="submission.status != 0"
          t="1736596442098"
          class="icon"
          viewBox="0 0 1024 1024"
          version="1.1"
          xmlns="http://www.w3.org/2000/svg"
          p-id="4857"
          id="mx_n_1736596442099"
          width="25"
          height="25"
        >
          <path
            d="M512 0C229.376 0 0 229.376 0 512s229.376 512 512 512 512-229.376 512-512S794.624 0 512 0z m218.624 672.256c15.872 15.872 15.872 41.984 0 57.856-8.192 8.192-18.432 11.776-29.184 11.776s-20.992-4.096-29.184-11.776L512 569.856l-160.256 160.256c-8.192 8.192-18.432 11.776-29.184 11.776s-20.992-4.096-29.184-11.776c-15.872-15.872-15.872-41.984 0-57.856L454.144 512 293.376 351.744c-15.872-15.872-15.872-41.984 0-57.856 15.872-15.872 41.984-15.872 57.856 0L512 454.144l160.256-160.256c15.872-15.872 41.984-15.872 57.856 0 15.872 15.872 15.872 41.984 0 57.856L569.856 512l160.768 160.256z"
            fill="#ffffff"
            p-id="4858"
          ></path>
        </svg>
        <svg
          v-else
          t="1736607219239"
          class="icon"
          viewBox="0 0 1024 1024"
          version="1.1"
          xmlns="http://www.w3.org/2000/svg"
          p-id="5058"
          id="mx_n_1736607219239"
          width="25"
          height="25"
        >
          <path
            d="M512 1015.345c-277.909 0-503.198-225.29-503.198-503.198s225.287-503.196 503.198-503.196c277.907 0 503.198 225.29 503.198 503.198s-225.29 503.196-503.198 503.196zM512 71.851c-243.163 0-440.295 197.134-440.295 440.297s197.134 440.295 440.295 440.295 440.295-197.134 440.295-440.295-197.134-440.297-440.295-440.297zM713.042 337.108c8.681-15.049 3.543-34.274-11.506-42.957s-34.274-3.543-42.957 11.506l-201.147 348.361-112.531-103.77c-11.856-12.674-31.756-13.329-44.45-1.453-12.676 11.876-13.308 31.778-1.432 44.452l143.776 132.617c11.876 12.674 31.778 13.308 44.452 1.432 3.825-3.582 225.793-390.19 225.793-390.19z"
            fill="#ffffff"
            p-id="5059"
          ></path>
        </svg>
      </div>
      <div class="mt-2 mb-2">
        <h1 class="text-2xl text-white font-bold mb-2">
          {{ statusMap[submission.status as unknown as keyof typeof statusMap] }}
        </h1>
        <p class="text-m" v-if="submission.status !== -2 && !isJudging(submission.status)">
          运行时间: <span class="font-medium">{{ submission.time_ms }} ms </span> 运行内存:
          <span class="font-medium">{{ formatMemory(submission.memory_kb) }} </span> 代码长度:
          <span class="font-medium">{{ formatLength(submission.code_bytes) }}</span> 语言:
          <span class="font-medium">{{ formatLanguageName(submissionLanguage) }}</span> 作者:
          <span class="font-medium">{{ authorLabel }}</span>
        </p>
        <p v-else>
          题目: <span class="font-medium">{{ problemLabel }}</span> 语言:
          <span class="font-medium">{{ formatLanguageName(submissionLanguage) }}</span> 作者:
          <span class="font-medium">{{ authorLabel }}</span>
        </p>
      </div>
    </div>

    <!-- Submission Info -->
    <DataTable
      v-if="submission.status !== -2 && !isJudging(submission.status)"
      :value="[submission]"
      class="bg-white mt-4 shadow text-sm"
      resizableColumns
      columnResizeMode="fit"
    >
      <Column field="submit_id" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">RunID</span>
        </template>
      </Column>
      <Column field="created_at" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">提交时间</span>
        </template>
        <template #body="slotProps">
          {{ formatTimeAgo(slotProps.data.created_at) }}
        </template>
      </Column>
      <Column style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">标题</span>
        </template>
        <template #body="slotProps">
          <RouterLink
            v-if="problemTarget"
            :to="problemTarget"
            class="text-blue-400 hover:text-blue-600 truncate"
          >
            {{ problemLabel }}
          </RouterLink>
          <span v-else>{{ problemLabel }}</span>
        </template>
      </Column>
      <Column
        field="status"
        :showFilterMatchModes="false"
        style="max-width: 10%; text-align: center"
      >
        <template #header>
          <span class="flex-1 text-center font-bold">状态</span>
        </template>
        <template #body="slotProps">
          <span
            :class="statusClassMap[slotProps.data.status]"
            class="p-1 px-4 text-base inline-block rounded"
          >
            {{ statusMap[slotProps.data.status] }}
          </span>
        </template>
      </Column>
      <Column style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">运行时间</span>
        </template>
        <template #body="slotProps"> {{ slotProps.data.time_ms }} ms </template>
      </Column>
      <Column style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">运行内存</span>
        </template>
        <template #body="slotProps">
          <span>
            {{ formatMemory(slotProps.data.memory_kb) }}
          </span>
        </template>
      </Column>
      <Column style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">代码长度</span>
        </template>
        <template #body="slotProps">
          <span>
            {{ formatLength(slotProps.data.code_bytes) }}
          </span>
        </template>
      </Column>
    </DataTable>
    <div
      v-if="
        submission.status === -2 || isJudging(submission.status) || isAbnormal(submission.status)
      "
    >
      <div class="bg-white dark:bg-gray-800 mt-6 p-4 rounded-md shadow">
        <h2 v-if="submission.status === -2" class="text-custom font-semibold mb-4">编译错误</h2>
        <h2 v-else-if="isJudging(submission.status)" class="text-custom font-semibold mb-4">
          请等待判题结束
        </h2>
        <h2 v-else class="text-custom font-semibold mb-4">异常状态</h2>
        <hr class="border-gray-300 my-2 mb-4" />
        <pre
          v-if="submission.can_view_error && submission.error_message"
        ><code>{{ submission.error_message }}</code></pre>
        <Button v-if="pollFailed" label="重试获取状态" outlined @click="retryProgress" />
      </div>
    </div>
    <div
      v-if="
        submission.status !== -2 &&
        !isJudging(submission.status) &&
        !isAbnormal(submission.status) &&
        submission.can_view_cases &&
        submission.cases?.length
      "
      class="bg-white dark:bg-gray-800 mt-6 p-4 rounded-md shadow"
    >
      <h2 class="text-custom font-semibold mb-4">测试点详情</h2>
      <hr class="border-gray-300 my-2 mb-4" />
      <div class="flex flex-wrap gap-2" style="justify-content: flex-start">
        <div
          v-for="(testCase, index) in submission.cases"
          :key="testCase.case_id"
          class="relative text-lg text-white font-bold text-center p-2 flex flex-col justify-center items-center"
          :class="testcaseClassMap[testCase.status]"
          style="aspect-ratio: 1 / 1; width: 110px; height: 110px"
        >
          <!-- 固定在左上角的编号 -->
          <p class="absolute top-2 left-2 font-medium">#{{ index + 1 }}</p>

          <!-- 垂直居中的状态和内存时间 -->
          <div class="flex flex-col justify-center items-center">
            <p class="text-2xl mt-2 mb-2 font-bold">
              {{ statusMapMin[testCase.status] }}
            </p>
            <p class="text-sm">{{ testCase.time_ms }}ms/{{ formatMemory(testCase.memory_kb) }}</p>
          </div>
        </div>
      </div>
    </div>
    <!-- 新增的代码显示区域 -->
    <div
      v-if="submission.can_view_code && submission.code"
      class="bg-white dark:bg-gray-800 mt-6 p-4 rounded-md shadow"
    >
      <h2 class="text-custom font-semibold mb-4">代码</h2>
      <hr class="border-gray-300 my-2 mb-4" />
      <pre><code ref="source" :class="`language-${highlightLanguage}`" class="line-numbers">{{ submission.code }}</code></pre>
    </div>
  </div>
</template>

<style scoped>
.text-custom {
  font-size: x-large;
}

.wa-color {
  background-color: #ed3f14;
}

.re-color {
  background-color: #9c3dcd;
}

.tle-color {
  background-color: #052242;
}
</style>
