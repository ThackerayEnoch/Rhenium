<script setup lang="ts">
import Button from 'primevue/button';
import Card from 'primevue/card';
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

const judges = computed(() => {
  if (summary.total_judgers === 0) return '未配置探测';
  if (summary.total_judgers == null || summary.online_judgers == null) return unavailable;
  return `进程可达 ${quantity(summary.online_judgers)}/${quantity(summary.total_judgers)}`;
});
const siteCounts = computed(() => [
  { label: '账户总数', value: quantity(summary.total_users, '个') },
  { label: '题目总数', value: quantity(summary.total_problems, '道') },
  { label: '公开题目', value: quantity(summary.public_problems, '道') },
  { label: '累计提交', value: quantity(summary.total_submissions, '份') },
  { label: '累计通过', value: quantity(summary.total_accepted, '份') },
]);
</script>

<template>
  <div class="grid min-w-0 items-stretch gap-4 sm:grid-cols-2 xl:grid-cols-4">
    <Card class="min-w-0 border-t-4 border-blue-500" role="group" aria-label="判题队列">
      <template #title>
        <h2 class="flex items-center gap-2 text-base">
          <i class="pi pi-inbox text-blue-500" aria-hidden="true" /> 判题队列
        </h2>
      </template>
      <template #content>
        <div class="flex flex-wrap items-center justify-between gap-2 text-sm">
          <span>待取消息</span>
          <Tag severity="warn" :value="quantity(summary.pending_queue_length, '条')" />
        </div>
        <p class="my-2 flex flex-wrap items-center gap-x-2 text-sm">
          <i
            class="pi"
            :class="
              (summary.online_judgers ?? 0) > 0
                ? 'pi-check-circle text-green-600 dark:text-green-400'
                : 'pi-desktop text-muted-color'
            "
            aria-hidden="true"
          />
          <span>判题机在线</span>
          <span class="tabular-nums">{{ judges }}</span>
        </p>
        <Button
          severity="secondary"
          size="small"
          class="w-fit max-w-full text-left"
          aria-haspopup="dialog"
          :aria-expanded="stuckOpen"
          :aria-controls="stuckOpen ? 'monitor-diagnostic' : undefined"
          @click="$emit('stuck')"
        >
          卡住提交 {{ quantity(summary.stuck_count, '份') }}
        </Button>
      </template>
    </Card>
    <Card class="min-w-0 border-t-4 border-emerald-500" role="group" aria-label="站点规模">
      <template #title>
        <h2 class="flex items-center gap-2 text-base">
          <i class="pi pi-users text-emerald-500" aria-hidden="true" /> 站点规模
        </h2>
      </template>
      <template #content>
        <dl class="space-y-1 text-sm">
          <div
            v-for="{ label, value } in siteCounts"
            :key="label"
            class="flex justify-between gap-2"
          >
            <dt class="text-muted-color">{{ label }}</dt>
            <dd class="font-medium tabular-nums">{{ value }}</dd>
          </div>
        </dl>
      </template>
    </Card>
    <Card class="min-w-0 border-t-4 border-indigo-500" role="group" aria-label="今日提交">
      <template #title>
        <h2 class="flex items-center gap-2 text-base">
          <i class="pi pi-chart-line text-indigo-500" aria-hidden="true" /> 今日提交
        </h2>
      </template>
      <template #content>
        <p class="text-2xl font-semibold tabular-nums">
          {{ currentDay ? quantity(summary.today_submissions, '份') : unavailable }}
        </p>
        <dl class="mt-2 space-y-1 text-sm">
          <div class="flex justify-between gap-2">
            <dt>今日通过</dt>
            <dd class="font-medium text-emerald-700 dark:text-emerald-300">
              {{ currentDay ? quantity(summary.today_accepted, '份') : unavailable }}
            </dd>
          </div>
          <div class="flex justify-between gap-2">
            <dt>AC 率</dt>
            <dd class="font-medium tabular-nums">
              {{
                currentDay
                  ? acceptanceRate(summary.today_submissions, summary.today_accepted)
                  : unavailable
              }}
            </dd>
          </div>
        </dl>
      </template>
    </Card>
    <Card class="min-w-0 border-t-4 border-orange-500" role="group" aria-label="运行态势">
      <template #title>
        <h2 class="flex items-center gap-2 text-base">
          <i class="pi pi-shield text-orange-500" aria-hidden="true" /> 运行态势
        </h2>
      </template>
      <template #content>
        <dl class="space-y-2 text-sm">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <dt>进行中比赛</dt>
            <dd><Tag severity="info" :value="quantity(summary.active_contest_count, '场')" /></dd>
          </div>
          <div class="flex flex-wrap items-center justify-between gap-2">
            <dt>未解决错误</dt>
            <dd>
              <Tag
                :severity="summary.unresolved_error_count > 0 ? 'danger' : 'success'"
                :value="quantity(summary.unresolved_error_count, '条')"
              />
            </dd>
          </div>
        </dl>
        <a href="#monitor-errors" class="mt-2 inline-block text-sm text-primary underline">
          查看最近错误
        </a>
      </template>
    </Card>
  </div>
</template>
