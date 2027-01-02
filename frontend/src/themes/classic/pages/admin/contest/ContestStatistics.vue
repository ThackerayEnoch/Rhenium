<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import type { ChartData, ChartOptions } from 'chart.js';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Chart from 'primevue/chart';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import ProgressBar from 'primevue/progressbar';
import ProgressSpinner from 'primevue/progressspinner';
import Tag from 'primevue/tag';
import { useApiClient } from '@/api/client';
import { useAdminContestStatistics } from '@/features/admin/contestStatistics';
import { useAuthSession } from '@/features/auth/injection';
import { getContest, type Contest } from '@/features/contests/api';
import {
  canExportContestSubmissions,
  useContestSubmissionExport,
} from '@/features/contests/submissionExport';
import { positiveId } from '@/features/submissions/progress';
import { layoutConfig } from '@/themes/classic/layout/layout';
import { formatDate, sequenceLabel } from '@/themes/classic/pages/contests/presentation';

const route = useRoute();
const client = useApiClient();
const auth = useAuthSession();
const contestId = computed(() => positiveId(route.params.contestId));
const { statistics, students, canViewStudents, page, pageSize, setStudentPage } =
  useAdminContestStatistics(contestId);

const contestMeta = ref<Contest>();
let metaRequest = 0;
let disposed = false;
onScopeDispose(() => {
  disposed = true;
  metaRequest += 1;
});

async function loadContestMeta(id: number | undefined) {
  const req = ++metaRequest;
  contestMeta.value = undefined;
  if (id === undefined) return;
  try {
    const loaded = await getContest(id, client);
    if (!disposed && req === metaRequest) contestMeta.value = loaded;
  } catch {
    // Keep statistics usable even if contest overview metadata is unavailable.
  }
}

watch(contestId, (id) => void loadContestMeta(id), { immediate: true });

const data = computed(() => statistics.data.value);
const studentPage = computed(() => students.data.value);
const trend = computed(() => data.value?.trend ?? []);
const showVerdictBreakdown = ref(false);
const canExportSubmissions = computed(() =>
  canExportContestSubmissions(auth.state.user, canViewStudents.value),
);
const { exporting, exportingScope, exportScope } = useContestSubmissionExport(
  () => contestId.value,
  () => contestMeta.value?.title,
);

const problems = computed(() =>
  (data.value?.problems ?? []).map((problem) => ({
    ...problem,
    passRate: problem.submission_count ? (problem.ac_count * 100) / problem.submission_count : 0,
  })),
);

const overallAcRate = computed(() => {
  const total = data.value?.total_submissions ?? 0;
  const ac = data.value?.total_ac ?? 0;
  return total > 0 ? `${((ac * 100) / total).toFixed(1)}%` : '—';
});

const participationRate = computed(() => {
  const registered = data.value?.registered_count ?? 0;
  const active = data.value?.active_submitter_count ?? 0;
  return registered > 0 ? `${((active * 100) / registered).toFixed(1)}%` : '—';
});

const phaseMeta = computed(() => {
  switch (contestMeta.value?.phase) {
    case 'upcoming':
      return { label: '未开始', severity: 'secondary' as const };
    case 'running':
      return { label: '进行中', severity: 'success' as const };
    case 'ended':
      return { label: '已结束', severity: 'info' as const };
    default:
      return undefined;
  }
});

const summaryCards = computed(() => {
  const totals = data.value;
  return [
    {
      label: '报名人数',
      value: totals?.registered_count ?? 0,
      sub: '已报名参赛账号',
      icon: 'pi pi-users',
      iconClass: 'bg-blue-500/10 text-blue-600 dark:bg-blue-400/15 dark:text-blue-400',
      valueClass: 'text-color',
    },
    {
      label: '活跃提交人数',
      value: totals?.active_submitter_count ?? 0,
      sub: `参赛提交率 ${participationRate.value}`,
      icon: 'pi pi-bolt',
      iconClass: 'bg-indigo-500/10 text-indigo-600 dark:bg-indigo-400/15 dark:text-indigo-400',
      valueClass: 'text-color',
    },
    {
      label: '总提交次数',
      value: totals?.total_submissions ?? 0,
      sub: `共 ${problems.value.length} 道赛题`,
      icon: 'pi pi-send',
      iconClass: 'bg-cyan-500/10 text-cyan-600 dark:bg-cyan-400/15 dark:text-cyan-400',
      valueClass: 'text-color',
    },
    {
      label: '总通过数',
      value: totals?.total_ac ?? 0,
      sub: `整体通过率 ${overallAcRate.value}`,
      icon: 'pi pi-check-circle',
      iconClass: 'bg-emerald-500/10 text-emerald-600 dark:bg-emerald-400/15 dark:text-emerald-400',
      valueClass: 'text-emerald-600 dark:text-emerald-400',
    },
  ];
});

const cardPt = {
  root: {
    class:
      'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm flex flex-col',
  },
  body: { class: '!p-4 sm:!p-5 flex-1 flex flex-col gap-3' },
  content: { class: '!p-0 flex-1 flex flex-col' },
};

const results = [
  { label: 'AC', field: 'ac_count', color: '#10b981' },
  { label: 'WA', field: 'wa_count', color: '#ef4444' },
  { label: 'TLE', field: 'tle_count', color: '#1e3a8a' },
  { label: 'MLE', field: 'mle_count', color: '#6366f1' },
  { label: 'RE', field: 're_count', color: '#9333ea' },
  { label: 'CE', field: 'ce_count', color: '#eab308' },
  { label: '其他', field: 'other_count', color: '#64748b' },
] as const;

const chartPalette = computed(() => {
  const dark = layoutConfig.darkTheme;
  return {
    text: dark ? '#e2e8f0' : '#334155',
    muted: dark ? '#94a3b8' : '#64748b',
    grid: dark ? 'rgba(148, 163, 184, 0.16)' : 'rgba(148, 163, 184, 0.24)',
    trendLine: dark ? '#38bdf8' : '#0284c7',
    trendFill: dark ? 'rgba(56, 189, 248, 0.16)' : 'rgba(2, 132, 199, 0.12)',
  };
});

const barChartData = computed<ChartData<'bar'>>(() => ({
  labels: problems.value.map((problem) => sequenceLabel(problem.display_seq)),
  datasets: results.map(({ label, field, color }) => ({
    label,
    backgroundColor: color,
    borderRadius: 3,
    data: problems.value.map((problem) => problem[field] ?? 0),
  })),
}));

const barChartOptions = computed<ChartOptions<'bar'>>(() => {
  const palette = chartPalette.value;
  return {
    maintainAspectRatio: false,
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
      legend: {
        position: 'bottom',
        labels: { color: palette.text, boxWidth: 12, padding: 14 },
      },
    },
    scales: {
      x: {
        stacked: true,
        ticks: { color: palette.muted },
        grid: { display: false },
      },
      y: {
        stacked: true,
        beginAtZero: true,
        ticks: { color: palette.muted, precision: 0 },
        grid: { color: palette.grid },
      },
    },
  };
});

const trendChartData = computed<ChartData<'line'>>(() => ({
  labels: trend.value.map((_, index) => formatBucketShort(index)),
  datasets: [
    {
      label: '提交次数',
      borderColor: chartPalette.value.trendLine,
      backgroundColor: chartPalette.value.trendFill,
      fill: true,
      tension: 0.3,
      pointRadius: 3,
      pointHoverRadius: 5,
      data: trend.value.map((bucket) => bucket.submission_count),
    },
  ],
}));

const trendChartOptions = computed<ChartOptions<'line'>>(() => {
  const palette = chartPalette.value;
  return {
    maintainAspectRatio: false,
    plugins: {
      legend: { display: false },
      tooltip: {
        callbacks: {
          title: ([point]) => (point ? bucketRange(point.dataIndex) : ''),
        },
      },
    },
    scales: {
      x: {
        ticks: { color: palette.muted, maxRotation: 0, autoSkip: true },
        grid: { display: false },
      },
      y: {
        beginAtZero: true,
        ticks: { color: palette.muted, precision: 0 },
        grid: { color: palette.grid },
      },
    },
  };
});

function problemLabel(problem: { display_seq: number; title: string }) {
  return `${sequenceLabel(problem.display_seq)}. ${problem.title}`;
}

function formatBucketShort(index: number) {
  const bucket = trend.value[index];
  if (!bucket) return '';
  const date = new Date(bucket.start_at);
  if (Number.isNaN(date.getTime())) {
    return `${Number((((index + 1) / trend.value.length) * 100).toFixed(0))}%`;
  }
  return date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit', hour12: false });
}

function bucketRange(index: number) {
  const bucket = trend.value[index];
  if (!bucket) return '';
  const suffix = index === trend.value.length - 1 ? '（含结束时刻）' : '';
  return `${formatDate(bucket.start_at)} – ${formatDate(bucket.end_at)}${suffix}`;
}

function completionPercent(solved: number) {
  const count = studentPage.value?.problem_count ?? 0;
  return count ? Math.min(100, Number(((solved * 100) / count).toFixed(1))) : 0;
}

function completionRate(solved: number) {
  const count = studentPage.value?.problem_count ?? 0;
  return `${(count ? (solved * 100) / count : 0).toFixed(1)}%`;
}

function refreshAll() {
  void statistics.load();
  if (canViewStudents.value) void students.load();
}
</script>

<template>
  <div class="flex w-full flex-col gap-5 px-2 pb-8 pt-2 md:px-4">
    <!-- Top Header -->
    <header class="flex min-w-0 flex-wrap items-center justify-between gap-3">
      <div class="flex min-w-0 items-center gap-3">
        <RouterLink
          :to="{ name: 'AdminContests' }"
          class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-surface-200 bg-surface-0 text-muted-color transition-colors hover:border-primary/40 hover:text-primary dark:border-surface-800 dark:bg-surface-900"
          aria-label="返回比赛列表"
        >
          <i class="pi pi-arrow-left text-sm" aria-hidden="true" />
        </RouterLink>
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-purple-500/10 text-purple-600 dark:bg-purple-400/15 dark:text-purple-400"
          aria-hidden="true"
        >
          <i class="pi pi-chart-bar text-lg" />
        </div>
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <h1 class="truncate text-xl font-semibold tracking-tight text-color md:text-2xl">
              {{ contestMeta?.title ?? `比赛 #${contestId ?? '—'} 统计` }}
            </h1>
            <Tag
              v-if="contestId !== undefined"
              :value="`#${contestId}`"
              severity="secondary"
              class="!text-xs tabular-nums"
            />
            <Tag
              v-if="phaseMeta"
              :value="phaseMeta.label"
              :severity="phaseMeta.severity"
              class="!text-xs"
            />
          </div>
          <p class="mt-0.5 text-xs text-muted-color">
            <template v-if="contestMeta">
              {{ formatDate(contestMeta.start_time) }} – {{ formatDate(contestMeta.end_time) }}
            </template>
            <template v-else>赛题通过率、判决分布、提交趋势与参赛学生明细</template>
          </p>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <RouterLink
          v-if="contestId !== undefined"
          :to="{ name: 'Contest', params: { contestId } }"
          class="p-button p-button-secondary p-button-outlined p-button-sm inline-flex items-center gap-1.5"
        >
          <i class="pi pi-external-link text-xs" aria-hidden="true" />
          <span>进入比赛</span>
        </RouterLink>
        <RouterLink
          v-if="contestId !== undefined && contestMeta?.can_edit_core"
          :to="{ name: 'EditContest', params: { contestId } }"
          class="p-button p-button-secondary p-button-outlined p-button-sm inline-flex items-center gap-1.5"
        >
          <i class="pi pi-pencil text-xs" aria-hidden="true" />
          <span>编辑比赛</span>
        </RouterLink>
        <Button
          v-if="contestId !== undefined && canExportSubmissions"
          type="button"
          label="导出所有 AC 提交"
          icon="pi pi-download"
          severity="secondary"
          outlined
          size="small"
          :loading="exportingScope === 'ac'"
          :disabled="exporting"
          @click="exportScope('ac')"
        />
        <Button
          v-if="contestId !== undefined && canExportSubmissions"
          type="button"
          label="导出全部提交"
          icon="pi pi-download"
          severity="secondary"
          outlined
          size="small"
          :loading="exportingScope === 'all'"
          :disabled="exporting"
          @click="exportScope('all')"
        />
        <Button
          type="button"
          label="刷新统计"
          icon="pi pi-refresh"
          severity="secondary"
          outlined
          size="small"
          :loading="statistics.loading.value"
          @click="refreshAll"
        />
      </div>
    </header>

    <!-- Loading / Error States -->
    <div
      v-if="statistics.loading.value && !data"
      class="flex flex-col items-center justify-center gap-3 rounded-xl border border-surface-200 bg-surface-0 py-24 dark:border-surface-800 dark:bg-surface-900"
    >
      <ProgressSpinner
        style="width: 44px; height: 44px"
        stroke-width="5"
        aria-label="加载比赛统计"
      />
      <span class="text-sm text-muted-color">正在加载比赛统计数据...</span>
    </div>

    <div
      v-else-if="statistics.error.value && !data"
      class="flex flex-col items-center justify-center gap-3 rounded-xl border border-dashed border-surface-200 bg-surface-0 py-16 text-center dark:border-surface-800 dark:bg-surface-900"
    >
      <i class="pi pi-exclamation-circle text-2xl text-red-500" aria-hidden="true" />
      <p class="text-sm text-muted-color">{{ statistics.error.value }}</p>
      <Button
        type="button"
        label="重试"
        icon="pi pi-refresh"
        size="small"
        @click="statistics.load"
      />
    </div>

    <template v-else-if="data">
      <!-- KPI Summary Cards -->
      <section aria-label="比赛核心指标" class="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <Card v-for="stat in summaryCards" :key="stat.label" :pt="cardPt">
          <template #content>
            <div class="flex items-start justify-between gap-3">
              <div class="min-w-0">
                <p class="text-xs font-medium text-muted-color">{{ stat.label }}</p>
                <p
                  class="mt-2 text-2xl font-bold tracking-tight tabular-nums"
                  :class="stat.valueClass"
                >
                  {{ stat.value }}
                </p>
                <p class="mt-1 text-xs text-muted-color tabular-nums">{{ stat.sub }}</p>
              </div>
              <span
                class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl"
                :class="stat.iconClass"
                aria-hidden="true"
              >
                <i :class="stat.icon" class="text-base" />
              </span>
            </div>
          </template>
        </Card>
      </section>

      <!-- Dual Charts -->
      <section aria-label="统计图表" class="grid min-w-0 gap-5 xl:grid-cols-12">
        <Card :pt="cardPt" class="xl:col-span-7">
          <template #content>
            <div class="mb-3 flex items-center justify-between gap-2">
              <div>
                <h2 class="text-base font-semibold text-color">各题判决分布</h2>
                <p class="mt-0.5 text-xs text-muted-color">
                  按赛题堆叠展示 AC / WA / TLE / MLE / RE / CE 数量
                </p>
              </div>
              <Tag
                :value="`${problems.length} 题`"
                severity="secondary"
                class="!text-xs tabular-nums"
              />
            </div>
            <div v-if="problems.length" class="h-[320px] w-full">
              <Chart
                :key="`bar-${layoutConfig.darkTheme}`"
                type="bar"
                :data="barChartData"
                :options="barChartOptions"
                :canvas-props="{ role: 'img', 'aria-label': '比赛各题判决分布' }"
                class="h-full w-full"
              />
            </div>
            <div
              v-else
              class="flex h-[320px] flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-surface-200 text-sm text-muted-color dark:border-surface-800"
            >
              <i class="pi pi-chart-bar text-2xl opacity-40" aria-hidden="true" />
              <span>暂无赛题判决数据</span>
            </div>
          </template>
        </Card>

        <Card :pt="cardPt" class="xl:col-span-5">
          <template #content>
            <div class="mb-3 flex items-center justify-between gap-2">
              <div>
                <h2 class="text-base font-semibold text-color">赛程提交趋势</h2>
                <p class="mt-0.5 text-xs text-muted-color">按比赛时间分桶统计提交量变化</p>
              </div>
              <Tag
                v-if="trend.length"
                :value="`${trend.length} 个区间`"
                severity="info"
                class="!text-xs tabular-nums"
              />
            </div>
            <div v-if="trend.length" class="h-[320px] w-full">
              <Chart
                :key="`trend-${layoutConfig.darkTheme}`"
                type="line"
                :data="trendChartData"
                :options="trendChartOptions"
                :canvas-props="{ role: 'img', 'aria-label': '比赛提交趋势' }"
                class="h-full w-full"
              />
            </div>
            <div
              v-else
              aria-label="提交趋势图数据暂不可用"
              class="flex h-[320px] flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-surface-200 text-sm text-muted-color dark:border-surface-800"
            >
              <i class="pi pi-chart-line text-2xl opacity-40" aria-hidden="true" />
              <span>提交趋势图数据暂不可用</span>
            </div>
          </template>
        </Card>
      </section>

      <!-- Per-Problem Table -->
      <Card :pt="cardPt">
        <template #content>
          <div class="mb-3 flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 class="text-base font-semibold text-color">各题提交明细</h2>
              <p class="mt-0.5 text-xs text-muted-color">
                支持按题号、提交数与通过率排序，可展开查看完整判决细分
              </p>
            </div>
            <Button
              v-if="problems.length"
              type="button"
              :label="showVerdictBreakdown ? '收起判决明细' : '展开判决明细'"
              :icon="showVerdictBreakdown ? 'pi pi-eye-slash' : 'pi pi-table'"
              severity="secondary"
              outlined
              size="small"
              @click="showVerdictBreakdown = !showVerdictBreakdown"
            />
          </div>

          <DataTable
            :value="problems"
            data-key="problem_id"
            sort-field="display_seq"
            :sort-order="1"
            striped-rows
            size="small"
            scrollable
          >
            <template #empty>
              <div class="py-8 text-center text-sm text-muted-color">本场比赛暂无赛题数据</div>
            </template>

            <Column field="display_seq" header="题号" sortable style="width: 5.5rem">
              <template #body="{ data: row }">
                <Tag
                  :value="sequenceLabel(row.display_seq)"
                  severity="contrast"
                  class="min-w-[2.2rem] justify-center !font-mono !text-xs !font-semibold"
                />
              </template>
            </Column>
            <Column field="problem_id" header="ID" style="width: 5.5rem">
              <template #body="{ data: row }">
                <span class="font-mono text-xs text-muted-color tabular-nums"
                  >#{{ row.problem_id }}</span
                >
              </template>
            </Column>
            <Column field="title" header="题目" style="min-width: 12rem">
              <template #body="{ data: row }">
                <RouterLink
                  class="font-medium text-primary hover:underline"
                  :to="{ name: 'ContestProblem', params: { contestId, seq: row.display_seq } }"
                >
                  {{ row.title }}
                </RouterLink>
              </template>
            </Column>
            <Column field="distinct_submitters" header="提交人数" sortable style="width: 6.5rem">
              <template #body="{ data: row }">
                <span class="tabular-nums">{{ row.distinct_submitters }}</span>
              </template>
            </Column>
            <Column field="submission_count" header="总提交" sortable style="width: 6rem">
              <template #body="{ data: row }">
                <span class="font-medium tabular-nums">{{ row.submission_count }}</span>
              </template>
            </Column>
            <Column field="ac_count" header="AC" sortable style="width: 5rem">
              <template #body="{ data: row }">
                <span class="font-semibold text-emerald-600 tabular-nums dark:text-emerald-400">
                  {{ row.ac_count }}
                </span>
              </template>
            </Column>
            <Column field="passRate" header="通过率" sortable style="min-width: 11rem">
              <template #body="{ data: row }">
                <div class="flex items-center gap-2.5">
                  <ProgressBar
                    :value="Number(row.passRate.toFixed(1))"
                    :show-value="false"
                    class="h-2 flex-1"
                  />
                  <span
                    class="w-14 shrink-0 text-right text-xs font-semibold tabular-nums"
                    :class="
                      row.passRate >= 50
                        ? 'text-emerald-600 dark:text-emerald-400'
                        : 'text-amber-600 dark:text-amber-400'
                    "
                  >
                    {{ row.passRate.toFixed(1) }}%
                  </span>
                </div>
              </template>
            </Column>

            <template v-if="showVerdictBreakdown">
              <Column field="wa_count" header="WA" style="width: 4.5rem">
                <template #body="{ data: row }">
                  <span class="text-red-500 tabular-nums">{{ row.wa_count }}</span>
                </template>
              </Column>
              <Column field="tle_count" header="TLE" style="width: 4.5rem">
                <template #body="{ data: row }">
                  <span class="tabular-nums">{{ row.tle_count }}</span>
                </template>
              </Column>
              <Column field="mle_count" header="MLE" style="width: 4.5rem">
                <template #body="{ data: row }">
                  <span class="tabular-nums">{{ row.mle_count }}</span>
                </template>
              </Column>
              <Column field="re_count" header="RE" style="width: 4.5rem">
                <template #body="{ data: row }">
                  <span class="tabular-nums">{{ row.re_count }}</span>
                </template>
              </Column>
              <Column field="ce_count" header="CE" style="width: 4.5rem">
                <template #body="{ data: row }">
                  <span class="tabular-nums">{{ row.ce_count }}</span>
                </template>
              </Column>
              <Column field="other_count" header="其他" style="width: 4.5rem">
                <template #body="{ data: row }">
                  <span class="text-muted-color tabular-nums">{{ row.other_count }}</span>
                </template>
              </Column>
            </template>
          </DataTable>
        </template>
      </Card>

      <!-- Student Statistics Section -->
      <Card v-if="canViewStudents" :pt="cardPt" aria-labelledby="student-statistics">
        <template #content>
          <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 id="student-statistics" class="text-base font-semibold text-color">
                参赛学生统计
              </h2>
              <p class="mt-0.5 text-xs text-muted-color">每位参赛者的解题进度与提交次数</p>
            </div>
            <Tag
              v-if="studentPage"
              :value="`共 ${studentPage.total} 人`"
              severity="secondary"
              class="!text-xs tabular-nums"
            />
          </div>

          <div
            v-if="students.loading.value && !studentPage"
            class="flex items-center justify-center gap-2 py-10 text-sm text-muted-color"
            role="status"
          >
            <ProgressSpinner style="width: 24px; height: 24px" stroke-width="6" />
            <span>正在加载学生数据...</span>
          </div>

          <div v-else-if="students.error.value" class="flex items-center justify-center gap-2 py-8">
            <span class="text-sm text-muted-color">{{ students.error.value }}</span>
            <Button
              type="button"
              label="重试学生数据"
              size="small"
              severity="secondary"
              outlined
              @click="setStudentPage(page)"
            />
          </div>

          <DataTable
            v-else-if="studentPage"
            :value="studentPage.items"
            data-key="user_id"
            striped-rows
            size="small"
            lazy
            :loading="students.loading.value"
            :paginator="studentPage.total > pageSize"
            :rows="pageSize"
            :first="(page - 1) * pageSize"
            :total-records="studentPage.total"
            @page="setStudentPage($event.page + 1)"
          >
            <template #empty>
              <div class="py-8 text-center text-sm text-muted-color">暂无参赛学生统计数据</div>
            </template>

            <Column field="user_id" header="用户 ID" style="width: 6.5rem">
              <template #body="{ data: student }">
                <span class="font-mono text-xs text-muted-color tabular-nums"
                  >#{{ student.user_id }}</span
                >
              </template>
            </Column>
            <Column field="username" header="用户名">
              <template #body="{ data: student }">
                <span class="font-medium text-color">{{ student.username?.trim() || '—' }}</span>
              </template>
            </Column>
            <Column field="nickname" header="昵称">
              <template #body="{ data: student }">
                <span class="text-color">{{ student.nickname?.trim() || '—' }}</span>
              </template>
            </Column>
            <Column field="solved_count" header="解题数" style="width: 7rem">
              <template #body="{ data: student }">
                <span class="font-semibold text-emerald-600 tabular-nums dark:text-emerald-400">
                  {{ student.solved_count }}
                  <span class="text-xs font-normal text-muted-color">
                    / {{ studentPage.problem_count }}
                  </span>
                </span>
              </template>
            </Column>
            <Column header="完成率" style="min-width: 11rem">
              <template #body="{ data: student }">
                <div class="flex items-center gap-2.5">
                  <ProgressBar
                    :value="completionPercent(student.solved_count)"
                    :show-value="false"
                    class="h-2 flex-1"
                  />
                  <span
                    class="w-12 shrink-0 text-right text-xs font-medium text-muted-color tabular-nums"
                  >
                    {{ completionRate(student.solved_count) }}
                  </span>
                </div>
              </template>
            </Column>
            <Column field="submission_count" header="提交次数" style="width: 6.5rem">
              <template #body="{ data: student }">
                <span class="tabular-nums">{{ student.submission_count }}</span>
              </template>
            </Column>
          </DataTable>
        </template>
      </Card>

      <Card v-else-if="data.can_view_student_statistics == null" :pt="cardPt">
        <template #content>
          <div
            aria-label="学生数据暂不可用"
            class="flex items-center justify-center gap-2 py-8 text-sm text-muted-color"
          >
            <i class="pi pi-info-circle" aria-hidden="true" />
            <span>学生数据暂不可用</span>
          </div>
        </template>
      </Card>
    </template>
  </div>
</template>
