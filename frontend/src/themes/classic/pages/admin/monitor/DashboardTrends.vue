<script setup lang="ts">
import { computed } from 'vue';
import Card from 'primevue/card';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import { timeLabel, unavailable } from '@/features/admin/monitorPresentation';
import { formatLanguageName } from '@/features/submissions/languageDisplay';
import DashboardChart from './DashboardChart.vue';

const { data, currentDay } = defineProps<{ data: MonitorOverview; currentDay: boolean }>();
const verdictNames = {
  accepted: '通过',
  wrong_answer: '答案错误',
  time_limit_exceeded: '超时',
  memory_limit_exceeded: '内存超限',
  runtime_error: '运行错误',
  compile_error: '编译错误',
  presentation_error: '格式错误',
  system_error: '系统错误',
  submitted_failed: '提交失败',
  cancelled: '已取消',
  pending: '排队中',
  compiling: '编译中',
  judging: '判题中',
} satisfies Record<keyof MonitorOverview['today_verdicts'], string>;

const verdicts = computed(() =>
  (Object.keys(verdictNames) as (keyof typeof verdictNames)[]).map((key) => ({
    id: key,
    label: verdictNames[key],
    values: [data.today_verdicts?.[key]],
  })),
);
const hasVerdicts = computed(() => verdicts.value.some((row) => row.values[0] !== 0));
const languages = computed(() =>
  data.today_languages?.map((language) => ({
    id: language.language_id,
    label:
      language.language_name === 'unknown'
        ? `未知语言 #${language.language_id}`
        : formatLanguageName(language.language_name),
    values: [language.submission_count, language.accepted_count],
  })),
);
const trend = computed(() =>
  data.hourly_trend?.map((hour) => ({
    id: hour.hour_start,
    label: timeLabel(hour.hour_start),
    axisLabel: new Date(hour.hour_start).toLocaleTimeString('zh-CN', {
      hour: '2-digit',
      minute: '2-digit',
      hour12: false,
    }),
    values: [hour.submissions, hour.accepted, hour.system_errors],
  })),
);
</script>

<template>
  <div class="grid min-w-0 items-stretch gap-4 lg:grid-cols-2">
    <Card class="min-w-0">
      <template #title>
        <h2 class="flex items-center gap-2 text-lg">
          <i class="pi pi-chart-line text-blue-500" aria-hidden="true" /> 近 24 小时提交趋势
        </h2>
      </template>
      <template #subtitle>当前小时尚未结束。系统错误含提交失败。</template>
      <template #content>
        <DashboardChart
          v-if="trend?.length"
          title="近 24 小时"
          table-id="monitor-trend-data"
          row-heading="本地时间"
          :rows="trend"
          :series="['提交', '通过', '系统错误']"
          kind="line"
        />
        <p v-else>近 24 小时趋势{{ unavailable }}</p>
      </template>
    </Card>
    <Card class="min-w-0">
      <template #title>
        <h2 class="flex items-center gap-2 text-lg">
          <i class="pi pi-chart-pie text-purple-500" aria-hidden="true" /> 今日提交分布
        </h2>
      </template>
      <template #subtitle v-if="currentDay">按判定结果与语言统计</template>
      <template #content>
        <p v-if="!currentDay" role="status">等待本地日期的最新分布。</p>
        <div v-else class="grid min-w-0 items-start gap-3 sm:grid-cols-2">
          <DashboardChart
            v-if="data.today_verdicts && hasVerdicts"
            title="判定"
            table-id="monitor-verdict-data"
            row-heading="判定状态"
            :rows="verdicts"
            :series="['提交']"
            kind="bar"
          />
          <p v-else>{{ data.today_verdicts ? '今日暂无提交' : '判定分布不可用' }}</p>
          <DashboardChart
            v-if="languages?.length"
            title="语言"
            table-id="monitor-language-data"
            row-heading="语言"
            :rows="languages"
            :series="['提交', '通过']"
            kind="bar"
          />
          <p v-else>{{ languages ? '今日暂无语言记录' : '语言分布不可用' }}</p>
        </div>
      </template>
    </Card>
  </div>
</template>
