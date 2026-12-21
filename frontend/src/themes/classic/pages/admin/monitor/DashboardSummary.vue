<script setup lang="ts">
import Button from 'primevue/button';
import Card from 'primevue/card';
import { computed } from 'vue';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import { quantity, unavailable } from '@/features/admin/monitorPresentation';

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
</script>

<template>
  <div class="grid min-w-0 gap-3 sm:grid-cols-2 xl:grid-cols-4">
    <Card class="min-w-0" role="group" aria-label="今日提交">
      <template #title><h2 class="text-base">今日提交</h2></template>
      <template #content>
        <p class="text-2xl font-semibold tabular-nums">
          {{ currentDay ? quantity(summary.today_submissions, '份') : unavailable }}
        </p>
        <p class="mt-1 text-sm text-muted-color">
          今日通过 {{ currentDay ? quantity(summary.today_accepted, '份') : unavailable }}
        </p>
      </template>
    </Card>
    <Card class="min-w-0" role="group" aria-label="本地判题">
      <template #title><h2 class="text-base">本地判题</h2></template>
      <template #content>
        <p class="text-sm text-muted-color">待取消息</p>
        <p class="text-2xl font-semibold tabular-nums">
          {{ quantity(summary.pending_queue_length, '条') }}
        </p>
        <p class="mt-1 text-sm text-muted-color">{{ judges }}</p>
        <Button
          severity="secondary"
          size="small"
          class="mt-2 w-fit max-w-full text-left"
          aria-haspopup="dialog"
          :aria-expanded="stuckOpen"
          :aria-controls="stuckOpen ? 'monitor-diagnostic' : undefined"
          @click="$emit('stuck')"
        >
          卡住提交 {{ quantity(summary.stuck_count, '份') }}
        </Button>
      </template>
    </Card>
    <Card class="min-w-0" role="group" aria-label="进行中比赛">
      <template #title><h2 class="text-base">进行中比赛</h2></template>
      <template #content
        ><p class="text-2xl font-semibold tabular-nums">
          {{ quantity(summary.active_contest_count, '场') }}
        </p></template
      >
    </Card>
    <Card class="min-w-0" role="group" aria-label="未解决错误">
      <template #title><h2 class="text-base">未解决错误</h2></template>
      <template #content>
        <p class="text-2xl font-semibold tabular-nums">
          {{ quantity(summary.unresolved_error_count, '条') }}
        </p>
        <a href="#monitor-errors" class="mt-1 inline-block text-sm text-primary underline"
          >查看最近错误</a
        >
      </template>
    </Card>
  </div>
</template>
