<script setup lang="ts">
import { computed, ref } from 'vue';
import Card from 'primevue/card';
import SelectButton from 'primevue/selectbutton';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import { timeLabel, unavailable } from '@/features/admin/monitorPresentation';
import { formatLanguageName } from '@/features/submissions/languageDisplay';
import DashboardChart from './DashboardChart.vue';

const { data, currentDay } = defineProps<{ data: MonitorOverview; currentDay: boolean }>();

type DistributionTab = 'verdict' | 'language';
const distributionTab = ref<DistributionTab>('verdict');
const tabOptions: { label: string; value: DistributionTab }[] = [
  { label: '判定', value: 'verdict' },
  { label: '语言', value: 'language' },
];

const cardPt = {
  root: {
    class:
      'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm flex flex-col',
  },
  body: { class: '!p-4 sm:!p-5 flex-1 flex flex-col gap-3' },
  content: { class: '!p-0 flex-1 flex flex-col' },
};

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

const activeVerdicts = computed(() =>
  verdicts.value
    .filter((row) => typeof row.values[0] === 'number' && row.values[0] > 0)
    .sort((a, b) => (b.values[0] ?? 0) - (a.values[0] ?? 0)),
);

const hasVerdicts = computed(() => verdicts.value.some((row) => row.values[0] !== 0));
const zeroVerdictCount = computed(() => verdicts.value.length - activeVerdicts.value.length);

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
  <div class="grid min-w-0 items-stretch gap-4 xl:grid-cols-12">
    <Card :pt="cardPt" class="xl:col-span-7">
      <template #content>
        <div class="mb-3 flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0">
            <h2 class="text-base font-semibold text-color">近 24 小时提交趋势</h2>
            <p class="mt-0.5 text-xs text-muted-color">当前小时尚未结束 · 系统错误含提交失败</p>
          </div>
        </div>
        <DashboardChart
          v-if="trend?.length"
          title="近 24 小时"
          table-id="monitor-trend-data"
          row-heading="本地时间"
          :rows="trend"
          :series="['提交', '通过', '系统错误']"
          kind="line"
          hide-heading
        />
        <p v-else class="text-sm text-muted-color">近 24 小时趋势{{ unavailable }}</p>
      </template>
    </Card>

    <Card :pt="cardPt" class="xl:col-span-5">
      <template #content>
        <div class="mb-3 flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0">
            <h2 class="text-base font-semibold text-color">今日提交分布</h2>
            <p v-if="currentDay" class="mt-0.5 text-xs text-muted-color">按判定结果与语言统计</p>
          </div>
          <SelectButton
            v-if="currentDay"
            v-model="distributionTab"
            :options="tabOptions"
            option-label="label"
            option-value="value"
            :allow-empty="false"
            size="small"
            aria-label="分布维度切换"
          />
        </div>

        <p v-if="!currentDay" role="status" class="text-sm text-muted-color">
          等待本地日期的最新分布。
        </p>

        <template v-else-if="distributionTab === 'verdict'">
          <DashboardChart
            v-if="data.today_verdicts && hasVerdicts"
            title="判定"
            table-id="monitor-verdict-data"
            row-heading="判定状态"
            :rows="verdicts"
            :chart-rows="activeVerdicts.length ? activeVerdicts : verdicts"
            :series="['提交']"
            kind="bar"
            hide-heading
            :footnote="
              zeroVerdictCount > 0 && activeVerdicts.length > 0
                ? `图表仅展示非零项（其余 ${zeroVerdictCount} 项为 0），切换数据表可查看全部 13 项`
                : undefined
            "
          />
          <div
            v-else
            class="flex flex-1 items-center justify-center rounded-xl border border-dashed border-surface-200 py-10 text-sm text-muted-color dark:border-surface-800"
          >
            {{ data.today_verdicts ? '今日暂无提交' : '判定分布不可用' }}
          </div>
        </template>

        <template v-else>
          <DashboardChart
            v-if="languages?.length"
            title="语言"
            table-id="monitor-language-data"
            row-heading="语言"
            :rows="languages"
            :series="['提交', '通过']"
            kind="bar"
            hide-heading
          />
          <div
            v-else
            class="flex flex-1 items-center justify-center rounded-xl border border-dashed border-surface-200 py-10 text-sm text-muted-color dark:border-surface-800"
          >
            {{ languages ? '今日暂无语言记录' : '语言分布不可用' }}
          </div>
        </template>
      </template>
    </Card>
  </div>
</template>
