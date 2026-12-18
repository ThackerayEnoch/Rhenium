<script setup lang="ts">
import { computed, nextTick, onScopeDispose, ref } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import ProgressSpinner from 'primevue/progressspinner';
import type { components } from '@/api/generated/schema';
import { useAuthSession } from '@/features/auth/injection';
import { getContestRank } from '@/features/contests/api';
import { useContestResource } from '@/features/contests/resource';
import { sequenceLabel } from './presentation';

type Row = components['schemas']['RankRowDto'];
type Cell = components['schemas']['RankCellDto'];
const { contestId, canManage } = defineProps<{ contestId: number; canManage: boolean }>();
const auth = useAuthSession();
const {
  data: rank,
  loading,
  failure,
  reload,
} = useContestResource(
  computed(() => contestId),
  () => getContestRank(contestId),
);
const rankedRows = computed(
  () => rank.value?.rows.map((row, index) => ({ ...row, rank: index + 1 })) ?? [],
);
const selfRank = computed(
  () => rankedRows.value.find(({ user_id }) => user_id === auth.state.user?.id)?.rank,
);
const first = ref(0);
const currentPageSize = ref(20);
const table = ref<HTMLElement>();
const selectedRank = ref<number>();
let timer: ReturnType<typeof setTimeout> | undefined;
onScopeDispose(() => clearTimeout(timer));

function getRowClass(row: Row & { rank: number }) {
  return row.rank === selectedRank.value ? 'current-user-row' : undefined;
}

async function locate() {
  if (selfRank.value === undefined) return;
  const index = selfRank.value - 1;
  first.value = Math.floor(index / currentPageSize.value) * currentPageSize.value;
  selectedRank.value = selfRank.value;
  await nextTick();
  table.value
    ?.querySelector('tr.current-user-row')
    ?.scrollIntoView({ behavior: 'smooth', block: 'center' });
  clearTimeout(timer);
  timer = setTimeout(() => {
    selectedRank.value = undefined;
  }, 3000);
}

function submissionsFor(userId: number, problemId?: number) {
  return {
    name: 'ContestSubmissions',
    params: { contestId },
    query: { user_id: userId, problem_id: problemId },
  };
}

function cellTarget(row: Row, index: number) {
  if (!canManage) return undefined;
  const cell = row.problems[index];
  const problem = rank.value?.problems[index];
  if (cell?.solved_submission_id) {
    return { name: 'Submission', params: { submissionId: cell.solved_submission_id } };
  }
  if (cell?.wrong_tries && problem) return submissionsFor(row.user_id, problem.problem_id);
  return undefined;
}

function attempts(cell: Cell) {
  return cell.wrong_tries + Number(cell.is_solved);
}

const acColor = ['bg-green-400', 'bg-green-500', 'bg-green-600', 'bg-green-700'];
const waColor = ['bg-red-400', 'bg-red-500', 'bg-red-600', 'bg-red-700'];
function getBackgroundClass(cell: Cell) {
  const count = attempts(cell);
  if (!count) return '';
  const colors = cell.is_solved ? acColor : waColor;
  return colors[Math.min(count - 1, colors.length - 1)];
}
</script>

<template>
  <div v-if="loading && !rank" class="flex flex-col items-center justify-center h-screen">
    <ProgressSpinner
      style="width: 50px; height: 50px"
      strokeWidth="8"
      fill="transparent"
      animationDuration=".5s"
      aria-label="Custom ProgressSpinner"
    />
    <span class="mt-2 text-gray-500">加载排行榜中...</span>
  </div>
  <div v-else-if="rank" class="rankings" ref="table">
    <p v-if="failure" role="alert">{{ failure.message }}</p>
    <DataTable
      :value="rankedRows"
      tableStyle="width: 1000px;min-height:60px"
      showGridlines
      paginator
      v-model:first="first"
      v-model:rows="currentPageSize"
      :rowsPerPageOptions="[10, 20, 50]"
      :rowClass="getRowClass"
    >
      <template #header>
        <div class="flex flex-wrap items-center justify-between gap-4">
          <div class="flex items-center gap-4">
            <span class="text-xl font-bold text-gray-700">排行榜</span>
            <div class="flex items-center gap-2">
              <Button
                label="刷新"
                icon="pi pi-refresh"
                size="small"
                @click="reload()"
                :disabled="loading"
                class="p-button-sm"
                severity="secondary"
              />
              <Button
                label="定位到我"
                icon="pi pi-map-marker"
                size="small"
                @click="locate"
                :disabled="!selfRank"
                class="p-button-sm"
                severity="info"
              />
            </div>
          </div>
        </div>
      </template>
      <Column
        field="ranking"
        style="text-align: center"
        headerStyle="background-color: #F8F8F9"
        headerClass="bg-red-400"
      >
        <template #header>
          <span class="flex-1 text-center font-bold">排名</span>
        </template>
        <template #body="slotProps">
          <span>{{ slotProps.data.rank }}</span>
        </template>
      </Column>
      <Column
        field="username"
        style="text-align: center; min-width: 100px"
        headerStyle="background-color: #F8F8F9"
      >
        <template #header>
          <span class="flex-1 text-center font-bold">用户名</span>
        </template>
        <template #body="slotProps">
          <span>{{ slotProps.data.user_id }}</span>
        </template>
      </Column>
      <Column
        field="nickname"
        style="text-align: center; min-width: 150px"
        headerStyle="background-color: #F8F8F9;"
      >
        <template #header>
          <span class="flex-1 text-center font-bold">姓名</span>
        </template>
        <template #body="slotProps">
          <span></span>
        </template>
      </Column>
      <Column
        field="totalPenalty"
        style="text-align: center"
        headerStyle="background-color: #F8F8F9"
      >
        <template #header>
          <span class="flex-1 text-center font-bold">总时间</span>
        </template>
        <template #body="slotProps">
          <span>{{ slotProps.data.total_penalty_mins }}</span>
        </template>
      </Column>
      <Column
        field="solvedCount"
        style="text-align: center"
        headerStyle="background-color: #F8F8F9"
      >
        <template #header>
          <span class="flex-1 text-center font-bold">AC</span>
        </template>
        <template #body="slotProps">
          <router-link
            v-if="slotProps.data.solved_count != 0"
            class="text-blue-500 hover:text-blue-700"
            :to="submissionsFor(slotProps.data.user_id)"
            >{{ slotProps.data.solved_count }}</router-link
          >
        </template>
      </Column>

      <Column
        v-for="(problem, index) in rank.problems"
        :key="problem.problem_id"
        headerStyle="background-color: #F8F8F9"
        style="text-align: center; padding: 0; min-width: 50px"
      >
        <template #header>
          <span class="flex-1 text-center font-bold">{{ sequenceLabel(problem.display_seq) }}</span>
        </template>
        <template #body="{ data }">
          <template v-if="data.problems[index]">
            <component
              :is="cellTarget(data, index) ? RouterLink : 'div'"
              :to="cellTarget(data, index)"
              class="h-20 w-full flex flex-col justify-center bg-opacity-75"
              :class="[
                getBackgroundClass(data.problems[index]),
                { 'cursor-pointer': cellTarget(data, index) },
              ]"
              :target="cellTarget(data, index) ? '_blank' : undefined"
              rel="noopener"
            >
              <div v-if="attempts(data.problems[index])">
                <div v-if="data.problems[index].is_first_blood" class="font-bold">※1st</div>
                <div v-if="data.problems[index].is_solved">
                  {{ data.problems[index].solved_time_mins }}
                </div>
                <div>
                  {{ attempts(data.problems[index]) }}
                  {{ attempts(data.problems[index]) === 1 ? 'try' : 'tries' }}
                </div>
              </div>
            </component>
          </template>
        </template>
      </Column>
    </DataTable>
  </div>
  <p v-else-if="failure" role="alert">
    {{ failure.message }} <Button label="重试" text @click="reload()" />
  </p>
</template>
<style scoped>
/* 当前用户行的样式 */
:deep(.current-user-row) {
  background-color: rgba(59, 130, 246, 0.1) !important;
  border-left: 3px solid #3b82f6 !important;
}

:deep(.current-user-row:hover) {
  background-color: rgba(59, 130, 246, 0.15) !important;
}
</style>
