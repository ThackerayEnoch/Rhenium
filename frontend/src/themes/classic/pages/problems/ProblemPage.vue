<script setup lang="ts">
import { watch } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import ProgressSpinner from 'primevue/progressspinner';
import type { ToastMessageOptions } from 'primevue/toast';
import { useToast } from 'primevue/usetoast';
import { useProblemDetails } from '@/features/problems/detail';
import AccessDenied from '../../components/AccessDenied.vue';

import ProblemStatement from './ProblemStatement.vue';

const { problem, loading, error, loadProblem, refreshCounts } = useProblemDetails();
const toast = useToast();

watch(error, (reason, _, onCleanup) => {
  if (reason !== 'forbidden') return;
  const message: ToastMessageOptions = {
    severity: 'warn',
    summary: '提示',
    detail: '您没有权限查看此题目',
    life: 3000,
  };
  toast.add(message);
  onCleanup(() => toast.remove(message));
});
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
    <ProblemStatement v-else-if="problem" :problem="problem" @settled="refreshCounts" />
  </div>
</template>
