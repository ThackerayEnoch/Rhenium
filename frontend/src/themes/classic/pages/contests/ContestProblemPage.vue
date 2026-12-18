<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import ProgressSpinner from 'primevue/progressspinner';
import { useContestProblem } from '@/features/contests/problem';
import AccessDenied from '../../components/AccessDenied.vue';
import ProblemStatement from '../problems/ProblemStatement.vue';
import { sequenceLabel } from './presentation';

const { id, problem, counts, canSubmit, refreshCounts } = useContestProblem();
const { data, loading, failure, reload } = problem;
const returnTo = computed(() =>
  id.value === undefined ? '/contests' : `/contests/${id.value}/problems`,
);
const statement = computed(() => {
  const item = data.value;
  return (
    item && {
      ...item,
      id: item.problem_id,
      display_id: sequenceLabel(item.display_seq),
      submission_count: counts.value?.submission_count,
      ac_count: counts.value?.ac_count,
      accepted: counts.value?.progress === 'accepted',
    }
  );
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
  <AccessDenied
    v-else-if="failure?.status === 401 || failure?.status === 403"
    :message="failure.message"
    btn-label="返回比赛题目"
    :btn-to="returnTo"
    btn-icon="pi pi-book"
  />
  <div
    v-else-if="!statement"
    class="flex flex-col items-center justify-center min-h-[20rem] gap-3"
    role="alert"
  >
    <h1>{{ failure?.status === 404 || !failure ? '赛题不存在' : failure.message }}</h1>
    <Button v-if="failure && failure.status !== 404" label="重试" @click="reload()" />
    <RouterLink :to="returnTo">返回比赛题目</RouterLink>
  </div>
  <ProblemStatement
    v-else
    :key="`${id}:${statement.id}`"
    :problem="statement"
    :contest-id="id"
    :submit-allowed="canSubmit"
    @settled="refreshCounts"
  />
</template>
