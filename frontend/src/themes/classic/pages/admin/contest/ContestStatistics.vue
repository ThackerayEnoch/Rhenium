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
        :canvas-props="{ role: 'img', 'aria-label': '比赛各题判决分布' }"
        class="shadow-md p-4 rounded-2xl h-[25rem] w-full"
      />
      <Chart
        v-if="trend.length"
        type="line"
        :data="trendChartData"
        :options="trendChartOptions"
        :canvas-props="{ role: 'img', 'aria-label': '比赛提交趋势' }"
        class="shadow-md rounded-2xl p-4 h-[25rem] w-full"
      />
      <div
        v-else
        aria-label="提交趋势图数据暂不可用"
        class="shadow-md rounded-2xl p-4 h-[25rem] w-full"
      >
        提交趋势图数据暂不可用
      </div>
    </div>

    <details v-if="problems.length" class="overflow-x-auto">
      <summary class="cursor-pointer">查看各题判决计数</summary>
      <table aria-label="各题判决计数" class="w-full text-left">
        <thead>
          <tr>
            <th scope="col">题目</th>
            <th v-for="result in results" :key="result.field" scope="col">{{ result.label }}</th>
            <th scope="col">总数</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="problem in problems" :key="problem.problem_id">
            <td>{{ problemLabel(problem) }}</td>
            <td v-for="result in results" :key="result.field">
              {{ problem[result.field] ?? '—' }}
            </td>
            <td>{{ problem.submission_count }}</td>
          </tr>
        </tbody>
      </table>
    </details>

    <details v-if="trend.length" class="overflow-x-auto">
      <summary class="cursor-pointer">查看各赛程区间提交次数（UTC）</summary>
      <ul>
        <li v-for="(bucket, index) in trend" :key="bucket.start_at">
          {{ bucketRange(index) }}：{{ bucket.submission_count }} 次
        </li>
      </ul>
    </details>

    <section
      v-if="canViewStudents"
      class="shadow-md rounded-2xl p-4"
      aria-labelledby="student-statistics"
    >
      <h2 id="student-statistics" class="text-lg font-bold">学生数据</h2>
      <p v-if="students.loading.value" role="status">正在加载学生数据…</p>
      <div v-else-if="students.error.value" role="alert">
        <p>{{ students.error.value }}</p>
        <Button label="重试学生数据" @click="setStudentPage(page)" />
      </div>
      <DataTable
        v-else-if="studentPage"
        :value="studentPage.items"
        data-key="user_id"
        lazy
        :paginator="studentPage.total > pageSize"
        :rows="pageSize"
        :first="(page - 1) * pageSize"
        :total-records="studentPage.total"
        @page="setStudentPage($event.page + 1)"
      >
        <template #empty>暂无学生数据</template>
        <Column field="user_id" header="用户 ID" />
        <Column field="username" header="用户名">
          <template #body="{ data: student }">{{ student.username?.trim() || '—' }}</template>
        </Column>
        <Column field="nickname" header="昵称">
          <template #body="{ data: student }">{{ student.nickname?.trim() || '—' }}</template>
        </Column>
        <Column field="solved_count" header="解题数" />
        <Column header="完成率">
          <template #body="{ data: student }">{{ completionRate(student.solved_count) }}</template>
        </Column>
        <Column field="submission_count" header="提交次数" />
      </DataTable>
    </section>
    <div
      v-else-if="data.can_view_student_statistics == null"
      class="shadow-md rounded-2xl min-h-[8rem] p-4"
      aria-label="学生数据暂不可用"
    >
      学生数据暂不可用
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import { useRoute, RouterLink } from 'vue-router';
import type { ChartData, ChartOptions } from 'chart.js';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Chart from 'primevue/chart';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import ProgressSpinner from 'primevue/progressspinner';
import { useAdminContestStatistics } from '@/features/admin/contestStatistics';
import { positiveId } from '@/features/submissions/progress';
import { sequenceLabel } from '../../contests/presentation';

const route = useRoute();
const contestId = computed(() => positiveId(route.params.contestId));
const { statistics, students, canViewStudents, page, pageSize, setStudentPage } =
  useAdminContestStatistics(contestId);
const data = computed(() => statistics.data.value);
const studentPage = computed(() => students.data.value);
const trend = computed(() => data.value?.trend ?? []);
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
  { label: 'TLE', field: 'tle_count', color: '--p-blue-900' },
  { label: 'MLE', field: 'mle_count', color: '--p-indigo-500' },
  { label: 'RE', field: 're_count', color: '--p-purple-500' },
  { label: 'CE', field: 'ce_count', color: '--p-yellow-500' },
  { label: '其他', field: 'other_count', color: '--p-slate-500' },
] as const;
const barChartData = computed<ChartData<'bar'>>(() => ({
  labels: problems.value.map((problem) => sequenceLabel(problem.display_seq)),
  datasets: results.map(({ label, field, color }) => ({
    label,
    backgroundColor: documentStyle.getPropertyValue(color),
    data: problems.value.map((problem) => problem[field] ?? null),
  })),
}));
const chartAxis = {
  stacked: true,
  ticks: { color: textColorSecondary },
  grid: { color: surfaceBorder },
};
const chartOptions: ChartOptions<'bar'> = {
  maintainAspectRatio: false,
  aspectRatio: 0.8,
  plugins: {
    tooltip: {
      mode: 'index',
      intersect: false,
      callbacks: {
        title: ([point]) => {
          const problem = point && problems.value[point.dataIndex];
          return problem ? problemLabel(problem) : '';
        },
        beforeBody: ([point]) => {
          const problem = point && problems.value[point.dataIndex];
          return problem
            ? results.map(({ label, field }) => `${label}：${problem[field] ?? '—'}`)
            : [];
        },
        label: () => '',
        footer: ([point]) => {
          const problem = point && problems.value[point.dataIndex];
          return problem ? `总数：${problem.submission_count}` : '';
        },
      },
    },
    legend: { labels: { color: textColor } },
  },
  scales: { x: chartAxis, y: { ...chartAxis } },
};

const trendChartData = computed<ChartData<'line'>>(() => ({
  labels: trend.value.map(
    (_, index) => `${Number((((index + 1) / trend.value.length) * 100).toFixed(2))}%`,
  ),
  datasets: [
    {
      label: '提交次数',
      borderColor: documentStyle.getPropertyValue('--p-cyan-500'),
      data: trend.value.map((bucket) => bucket.submission_count),
    },
  ],
}));
const trendChartOptions: ChartOptions<'line'> = {
  maintainAspectRatio: false,
  plugins: {
    tooltip: { callbacks: { title: ([point]) => (point ? bucketRange(point.dataIndex) : '') } },
  },
  scales: { y: { beginAtZero: true, ticks: { precision: 0 } } },
};

function problemLabel(problem: { display_seq: number; title: string }) {
  return `${sequenceLabel(problem.display_seq)}. ${problem.title}`;
}

function bucketRange(index: number) {
  const bucket = trend.value[index];
  if (!bucket) return '';
  const end = index === trend.value.length - 1 ? '，含结束时刻' : '，不含结束时刻';
  return `${bucket.start_at} – ${bucket.end_at}（UTC${end}）`;
}

function completionRate(solved: number) {
  const count = studentPage.value?.problem_count ?? 0;
  return `${(count ? (solved * 100) / count : 0).toFixed(2)}%`;
}
</script>

<style scoped>
.shadow-md {
  box-shadow: 0px 4px 6px rgba(0, 0, 0, 0.1);
}
</style>
