<template>
  <div
    v-if="statistics.loading.value && !statistics.data.value"
    class="flex flex-col items-center justify-center h-screen"
  >
    <ProgressSpinner
      style="width: 50px; height: 50px"
      strokeWidth="8"
      fill="transparent"
      animationDuration=".5s"
      aria-label="加载比赛统计"
    />
    <span class="mt-2 text-gray-500">加载统计信息中...</span>
  </div>
  <div v-else-if="statistics.error.value" class="p-6" role="alert">
    <p>{{ statistics.error.value }}</p>
    <Button label="重试" @click="statistics.load" />
  </div>
  <div v-else-if="data" class="p-6 space-y-6">
    <div class="grid grid-cols-4 gap-4">
      <Card v-for="stat in summary" :key="stat.label" class="p-0 shadow-md rounded">
        <template #content>
          <div class="text-xl font-bold" :class="stat.color">{{ stat.value }}</div>
          <div class="text-gray-500">{{ stat.label }}</div>
        </template>
      </Card>
    </div>

    <DataTable :value="problems" sortField="display_seq" :sortOrder="1" class="shadow-md rounded">
      <Column field="problem_id" header="ID" />
      <Column field="display_seq" header="题号" sortable>
        <template #body="{ data: row }"><span>{{ sequenceLabel(row.display_seq) }}</span></template>
      </Column>
      <Column field="title" header="题目">
        <template #body="{ data: row }">
          <RouterLink
            class="text-blue-500 hover:text-blue-700"
            :to="{ name: 'ContestProblem', params: { contestId, seq: row.display_seq } }"
            >{{ row.title }}</RouterLink
          >
        </template>
      </Column>
      <Column field="submission_count" header="总提交次数" sortable />
      <Column field="passRate" header="通过率" sortable>
        <template #body="{ data: row }">
          <span :class="row.passRate > 50 ? 'text-green-500' : 'text-red-500'"
            >{{ row.passRate.toFixed(2) }}%</span
          >
        </template>
      </Column>
    </DataTable>

    <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
      <Chart
        type="bar"
        :data="barChartData"
        :options="chartOptions"
        class="shadow-md p-4 rounded-2xl h-[25rem] w-full"
      />
      <div aria-label="提交趋势图数据暂不可用" class="shadow-md rounded-2xl p-4 h-[25rem] w-full" />
    </div>

    <div class="shadow-md rounded-2xl min-h-[8rem]" aria-label="学生数据暂不可用" />
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import { useRoute, RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Chart from 'primevue/chart';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import ProgressSpinner from 'primevue/progressspinner';
import { useAdminContestStatistics } from '@/features/admin/contests';
import { positiveId } from '@/features/submissions/progress';
import { sequenceLabel } from '../../contests/presentation';

const route = useRoute();
const contestId = computed(() => positiveId(route.params.contestId));
const statistics = useAdminContestStatistics(contestId);
const data = computed(() => statistics.data.value);
const problems = computed(() =>
  (data.value?.problems ?? []).map((problem) => ({
    ...problem,
    passRate: problem.submission_count ? (problem.ac_count * 100) / problem.submission_count : 0,
  })),
);
const summary = computed(() => {
  const totals = data.value;
  return [
    { label: '报名人数', value: totals?.registered_count ?? 0, color: 'text-green-500' },
    { label: '活跃提交人数', value: totals?.active_submitter_count ?? 0, color: 'text-green-500' },
    { label: '总提交次数', value: totals?.total_submissions ?? 0, color: 'text-blue-500' },
    { label: '总通过数', value: totals?.total_ac ?? 0, color: 'text-red-500' },
  ];
});
const documentStyle = getComputedStyle(document.documentElement);
const textColor = documentStyle.getPropertyValue('--p-text-color');
const textColorSecondary = documentStyle.getPropertyValue('--p-text-muted-color');
const surfaceBorder = documentStyle.getPropertyValue('--p-content-border-color');
const results = [
  { label: 'AC', field: 'ac_count', color: '--p-green-500' },
  { label: 'WA', field: 'wa_count', color: '--p-red-500' },
  { label: 'RE', field: 're_count', color: '--p-purple-500' },
  { label: 'CE', field: 'ce_count', color: '--p-yellow-500' },
  { label: 'TLE', field: 'tle_count', color: '--p-blue-900' },
] as const;
const barChartData = computed(() => ({
  labels: problems.value.map((problem) => sequenceLabel(problem.display_seq)),
  datasets: results.map(({ label, field, color }) => ({
    type: 'bar',
    label,
    backgroundColor: documentStyle.getPropertyValue(color),
    data: problems.value.map((problem) => problem[field]),
  })),
}));
const chartAxis = {
  stacked: true,
  ticks: { color: textColorSecondary },
  grid: { color: surfaceBorder },
};
const chartOptions = {
  maintainAspectRatio: false,
  aspectRatio: 0.8,
  plugins: {
    tooltips: { mode: 'index', intersect: false },
    legend: { labels: { color: textColor } },
  },
  scales: { x: chartAxis, y: { ...chartAxis } },
};
</script>

<style scoped>
.shadow-md {
  box-shadow: 0px 4px 6px rgba(0, 0, 0, 0.1);
}
</style>
