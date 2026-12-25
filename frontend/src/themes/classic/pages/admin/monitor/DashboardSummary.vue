<script setup lang="ts">
import Button from 'primevue/button';
import Card from 'primevue/card';
import ProgressBar from 'primevue/progressbar';
import Tag from 'primevue/tag';
import { computed } from 'vue';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import { acceptanceRate, quantity, unavailable } from '@/features/admin/monitorPresentation';

const { summary, currentDay, stuckOpen } = defineProps<{
  summary: MonitorOverview['summary'];
  currentDay: boolean;
  stuckOpen: boolean;
}>();
defineEmits<{ stuck: [] }>();

const cardPt = {
  root: {
    class:
      'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm transition-colors hover:!border-surface-300 dark:hover:!border-surface-700 flex flex-col',
  },
  body: { class: '!p-4 sm:!p-5 flex-1 flex flex-col justify-between gap-3' },
  content: { class: '!p-0 flex-1 flex flex-col justify-between gap-3' },
};

const judges = computed(() => {
  if (summary.total_judgers === 0) return '未配置探测';
  if (summary.total_judgers == null || summary.online_judgers == null) return unavailable;
  return `进程可达 ${quantity(summary.online_judgers)}/${quantity(summary.total_judgers)}`;
});

const judgeSeverity = computed(() => {
  if (
    summary.total_judgers === 0 ||
    summary.total_judgers == null ||
    summary.online_judgers == null
  )
    return 'secondary';
  if (summary.online_judgers === 0) return 'danger';
  if (summary.online_judgers < summary.total_judgers) return 'warn';
  return 'success';
});

const acRateText = computed(() =>
  currentDay ? acceptanceRate(summary.today_submissions, summary.today_accepted) : unavailable,
);

const acProgress = computed(() => {
  if (!currentDay) return 0;
  const total = summary.today_submissions;
  const accepted = summary.today_accepted;
  if (total == null || accepted == null || !Number.isFinite(total) || total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((accepted / total) * 1000) / 10));
});

const hasStuck = computed(() => (summary.stuck_count ?? 0) > 0);
const hasUnresolvedErrors = computed(() => (summary.unresolved_error_count ?? 0) > 0);

const siteCounts = computed(() => [
  { label: '账户总数', value: quantity(summary.total_users, '个') },
  { label: '题目总数', value: quantity(summary.total_problems, '道') },
  { label: '公开题目', value: quantity(summary.public_problems, '道') },
]);
</script>

<template>
  <div class="grid min-w-0 items-stretch gap-4 sm:grid-cols-2 xl:grid-cols-4">
    <!-- KPI 1: 今日提交 -->
    <Card :pt="cardPt" role="group" aria-label="今日提交">
      <template #content>
        <div class="flex items-center justify-between gap-2">
          <h2 class="text-sm font-medium text-muted-color">今日提交</h2>
          <span
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-emerald-500/10 text-emerald-600 dark:bg-emerald-400/15 dark:text-emerald-400"
            aria-hidden="true"
          >
            <i class="pi pi-chart-line text-sm" />
          </span>
        </div>

        <div class="space-y-2">
          <div class="flex flex-wrap items-baseline gap-2">
            <p class="text-2xl font-bold tracking-tight text-color tabular-nums sm:text-3xl">
              {{ currentDay ? quantity(summary.today_submissions, '份') : unavailable }}
            </p>
            <Tag
              :severity="currentDay && (summary.today_accepted ?? 0) > 0 ? 'success' : 'secondary'"
              :value="`AC ${acRateText}`"
              class="!text-xs tabular-nums"
            />
          </div>
          <ProgressBar :value="acProgress" :show-value="false" aria-hidden="true" class="!h-1.5" />
        </div>

        <dl
          class="flex items-center justify-between gap-2 border-t border-surface-200/80 pt-2.5 text-xs dark:border-surface-800"
        >
          <dt class="text-muted-color">今日通过</dt>
          <dd class="font-semibold text-emerald-600 tabular-nums dark:text-emerald-400">
            {{ currentDay ? quantity(summary.today_accepted, '份') : unavailable }}
          </dd>
        </dl>
      </template>
    </Card>

    <!-- KPI 2: 判题队列 -->
    <Card :pt="cardPt" role="group" aria-label="判题队列">
      <template #content>
        <div class="flex items-center justify-between gap-2">
          <h2 class="text-sm font-medium text-muted-color">判题队列 · 待取消息</h2>
          <span
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-blue-500/10 text-blue-600 dark:bg-blue-400/15 dark:text-blue-400"
            aria-hidden="true"
          >
            <i class="pi pi-inbox text-sm" />
          </span>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <p class="text-2xl font-bold tracking-tight text-color tabular-nums sm:text-3xl">
            {{ quantity(summary.pending_queue_length, '条') }}
          </p>
          <Tag :severity="judgeSeverity" :value="judges" class="!text-xs tabular-nums" />
        </div>

        <div
          class="flex flex-wrap items-center justify-between gap-2 border-t border-surface-200/80 pt-2 text-xs dark:border-surface-800"
        >
          <span class="text-muted-color">超时积压</span>
          <Button
            :severity="hasStuck ? 'warn' : 'secondary'"
            size="small"
            text
            :label="`卡住提交 ${quantity(summary.stuck_count, '份')}`"
            icon="pi pi-arrow-up-right"
            icon-pos="right"
            class="!px-2.5 !py-1 !text-xs font-semibold tabular-nums whitespace-nowrap"
            :class="
              hasStuck
                ? '!bg-amber-500/10 hover:!bg-amber-500/20'
                : '!bg-surface-100 hover:!bg-surface-200 dark:!bg-surface-800 dark:hover:!bg-surface-700'
            "
            aria-haspopup="dialog"
            :aria-expanded="stuckOpen"
            :aria-controls="stuckOpen ? 'monitor-diagnostic' : undefined"
            @click="$emit('stuck')"
          />
        </div>
      </template>
    </Card>

    <!-- KPI 3: 站点规模 -->
    <Card :pt="cardPt" role="group" aria-label="站点规模">
      <template #content>
        <div class="flex items-center justify-between gap-2">
          <h2 class="text-sm font-medium text-muted-color">站点规模 · 累计提交</h2>
          <span
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-violet-500/10 text-violet-600 dark:bg-violet-400/15 dark:text-violet-400"
            aria-hidden="true"
          >
            <i class="pi pi-users text-sm" />
          </span>
        </div>

        <div class="flex flex-wrap items-baseline gap-2">
          <p class="text-2xl font-bold tracking-tight text-color tabular-nums sm:text-3xl">
            {{ quantity(summary.total_submissions, '份') }}
          </p>
          <span class="text-xs text-muted-color tabular-nums">
            累计通过 {{ quantity(summary.total_accepted, '份') }}
          </span>
        </div>

        <dl
          class="grid grid-cols-3 gap-2 border-t border-surface-200/80 pt-2.5 text-xs dark:border-surface-800"
        >
          <div v-for="{ label, value } in siteCounts" :key="label" class="min-w-0">
            <dt class="truncate text-muted-color">{{ label }}</dt>
            <dd class="mt-0.5 truncate font-semibold text-color tabular-nums">{{ value }}</dd>
          </div>
        </dl>
      </template>
    </Card>

    <!-- KPI 4: 运行态势 -->
    <Card :pt="cardPt" role="group" aria-label="运行态势">
      <template #content>
        <div class="flex items-center justify-between gap-2">
          <h2 class="text-sm font-medium text-muted-color">运行态势 · 未解决错误</h2>
          <span
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
            :class="
              hasUnresolvedErrors
                ? 'bg-red-500/10 text-red-600 dark:bg-red-400/15 dark:text-red-400'
                : 'bg-emerald-500/10 text-emerald-600 dark:bg-emerald-400/15 dark:text-emerald-400'
            "
            aria-hidden="true"
          >
            <i class="pi pi-shield text-sm" />
          </span>
        </div>

        <div class="flex flex-wrap items-baseline gap-2.5">
          <p
            class="text-2xl font-bold tracking-tight tabular-nums sm:text-3xl"
            :class="
              hasUnresolvedErrors
                ? 'text-red-600 dark:text-red-400'
                : 'text-emerald-600 dark:text-emerald-400'
            "
          >
            {{ quantity(summary.unresolved_error_count, '条') }}
          </p>
          <a href="#monitor-errors" class="text-xs font-medium text-primary hover:underline">
            查看最近错误
          </a>
        </div>

        <dl
          class="flex items-center justify-between gap-2 border-t border-surface-200/80 pt-2.5 text-xs dark:border-surface-800"
        >
          <dt class="text-muted-color">进行中比赛</dt>
          <dd>
            <Tag
              :severity="(summary.active_contest_count ?? 0) > 0 ? 'info' : 'secondary'"
              :value="quantity(summary.active_contest_count, '场')"
              class="!text-xs tabular-nums"
            />
          </dd>
        </dl>
      </template>
    </Card>
  </div>
</template>
