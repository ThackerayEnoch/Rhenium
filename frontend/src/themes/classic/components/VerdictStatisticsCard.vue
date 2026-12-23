<script setup lang="ts">
import { computed, ref } from 'vue';
import Button from 'primevue/button';
import ProgressBar from 'primevue/progressbar';
import Skeleton from 'primevue/skeleton';
import Tag from 'primevue/tag';
import type { ProblemStatistics } from '@/features/problems/api';
import { attemptStatusTag, verdictColors } from '../shared/attemptStatus';

const { statistics, title, closable } = defineProps<{
  statistics?: Omit<ProblemStatistics, 'problem_id'>;
  title?: string;
  closable?: boolean;
}>();
const emit = defineEmits<{ close: [] }>();
const closeButton = ref<InstanceType<typeof Button>>();
defineExpose({ focusClose: () => closeButton.value?.$el.focus() });

const verdictFields = [
  ['AC', 'ac_count', 'bg-[#10b981] text-white'],
  ['WA', 'wa_count', 'bg-[#f56c6c] text-white'],
  ['TLE', 'tle_count', 'bg-black text-white'],
  ['MLE', 'mle_count', 'bg-black text-white'],
  ['RE', 're_count', 'bg-[#9c3dcd] text-white'],
  ['CE', 'ce_count', 'bg-[#eab308] text-gray-900'],
] as const;

const verdicts = computed(() =>
  verdictFields.map(([label, field, badgeClass]) => {
    const percentage =
      statistics && statistics.submission_count > 0
        ? (statistics[field] / statistics.submission_count) * 100
        : 0;
    return { label, badgeClass, percentage, text: `${percentage.toFixed(2)}%` };
  }),
);
</script>

<template>
  <section class="card p-4 bg-white dark:bg-gray-800 shadow-md" aria-label="提交统计">
    <header v-if="title || closable" class="mb-4 flex items-center gap-2">
      <h2 class="min-w-0 flex-1 break-words text-xl font-bold" :class="{ 'text-center': title }">
        {{ title ?? '提交统计' }}
      </h2>
      <Button
        v-if="closable"
        ref="closeButton"
        icon="pi pi-times"
        text
        rounded
        size="small"
        severity="secondary"
        aria-label="隐藏统计"
        @click="emit('close')"
      />
    </header>
    <div class="flex flex-col space-y-4">
      <div
        v-for="verdict in verdicts"
        :key="verdict.label"
        class="flex items-center justify-between"
      >
        <Tag v-bind="attemptStatusTag(verdict.label)" class="mr-2 w-12 shrink-0 text-center" />
        <Skeleton v-if="!statistics" width="100%" />
        <div v-else class="relative w-full">
          <ProgressBar
            :value="verdict.percentage"
            :show-value="verdict.percentage >= 20"
            :aria-label="`${verdict.label} 占比`"
            :aria-valuetext="verdict.text"
            :style="{ '--verdict-color': verdictColors[verdict.label] }"
            class="verdict-progress"
          >
            <span
              class="text-xs tabular-nums"
              :class="['AC', 'WA', 'CE'].includes(verdict.label) ? 'text-gray-900' : 'text-white'"
              >{{ verdict.text }}</span
            >
          </ProgressBar>
          <div
            v-if="verdict.percentage < 20"
            aria-hidden="true"
            class="pointer-events-none absolute inset-0 grid place-items-center"
          >
            <span
              class="rounded px-1 text-xs font-semibold tabular-nums"
              :class="verdict.badgeClass"
            >
              {{ verdict.text }}
            </span>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.verdict-progress :deep(.p-progressbar-value) {
  background-color: var(--verdict-color) !important;
  justify-content: center;
}
</style>
