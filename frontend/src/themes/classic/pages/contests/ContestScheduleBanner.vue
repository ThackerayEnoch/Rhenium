<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';
import ProgressBar from 'primevue/progressbar';
import type { Contest } from '@/features/contests/api';
import { contestTime, formatContestTime } from './presentation';

const props = defineProps<{
  contest: Contest;
  phase: 'upcoming' | 'running' | 'ended';
}>();

const emit = defineEmits<{
  phaseBoundary: [];
}>();

const now = ref(Date.now());
const receivedAt = ref(Date.now());
let clockTimer: ReturnType<typeof setInterval> | undefined;

const startMs = computed(() => Date.parse(props.contest.start_time));
const endMs = computed(() => Date.parse(props.contest.end_time));
const startLabel = computed(() => formatContestTime(props.contest.start_time));
const endLabel = computed(() => formatContestTime(props.contest.end_time));

const currentTime = computed(() => contestTime(props.contest, now.value, receivedAt.value));
const isEnded = computed(
  () =>
    props.phase === 'ended' || !Number.isFinite(endMs.value) || currentTime.value >= endMs.value,
);

function stopClock() {
  if (clockTimer !== undefined) {
    clearInterval(clockTimer);
    clockTimer = undefined;
  }
}

function syncClock() {
  if (isEnded.value) {
    stopClock();
    return;
  }
  if (clockTimer === undefined) {
    clockTimer = setInterval(() => {
      now.value = Date.now();
    }, 1000);
  }
}

watch(
  () => props.contest,
  () => {
    const timestamp = Date.now();
    receivedAt.value = timestamp;
    now.value = timestamp;
    syncClock();
  },
  { immediate: true, flush: 'sync' },
);

watch(isEnded, () => syncClock(), { flush: 'sync' });

const timeProgress = computed(() => {
  const start = startMs.value;
  const end = endMs.value;
  if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start) return 0;
  return Number(
    Math.min(100, Math.max(0, ((currentTime.value - start) * 100) / (end - start))).toFixed(2),
  );
});

const remainingTime = computed(() => {
  const start = startMs.value;
  const end = endMs.value;
  const seconds = Math.floor(
    ((currentTime.value < start ? start : end) - currentTime.value) / 1000,
  );
  if (seconds <= 0) return currentTime.value < start ? '即将开始' : '00:00:00';
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const remaining = seconds % 60;
  const clock = [hours, minutes, remaining].map((value) => String(value).padStart(2, '0'));
  if (days) return `${days}天 ${clock.join(':')}`;
  if (hours) return clock.join(':');
  if (minutes) return clock.slice(1).join(':');
  return `${remaining}秒`;
});

watch(
  () =>
    props.phase !== 'ended' &&
    currentTime.value >= (props.phase === 'upcoming' ? startMs.value : endMs.value),
  (crossed) => {
    if (crossed) emit('phaseBoundary');
  },
);

onUnmounted(() => stopClock());

function getProgressBarColor(accuracy: number) {
  if (accuracy < 40) return 'progress-80';
  if (accuracy < 60) return 'progress-60';
  if (accuracy < 80) return 'progress-40';
  return 'progress-20';
}
</script>

<template>
  <div class="w-full bg-white p-6 my-3 shadow-lg flex flex-col items-center dark:bg-gray-800">
    <div class="w-full flex justify-between items-center">
      <h1 class="my-2 font-bold text-gray-600 text-2xl text-center flex-grow dark:text-white">
        {{ contest.title }}
      </h1>
      <div class="mr-4 px-3 py-1 bg-blue-500 rounded-md text-white flex items-center space-x-1">
        <svg
          class="w-4 h-4"
          xmlns="http://www.w3.org/2000/svg"
          fill="none"
          viewBox="0 0 24 24"
          stroke-width="1.5"
          stroke="currentColor"
        >
          <path
            stroke-linecap="round"
            stroke-linejoin="round"
            d="M16.5 18.75h-9m9 0a3 3 0 0 1 3 3h-15a3 3 0 0 1 3-3m9 0v-3.375c0-.621-.503-1.125-1.125-1.125h-.871M7.5 18.75v-3.375c0-.621.504-1.125 1.125-1.125h.872m5.007 0H9.497m5.007 0a7.454 7.454 0 0 1-.982-3.172M9.497 14.25a7.454 7.454 0 0 0 .981-3.172M5.25 4.236c-.982.143-1.954.317-2.916.52A6.003 6.003 0 0 0 7.73 9.728M5.25 4.236V4.5c0 2.108.966 3.99 2.48 5.228M5.25 4.236V2.721C7.456 2.41 9.71 2.25 12 2.25c2.291 0 4.545.16 6.75.47v1.516M7.73 9.728a6.726 6.726 0 0 0 2.748 1.35m8.272-6.842V4.5c0 2.108-.966 3.99-2.48 5.228m2.48-5.492a46.32 46.32 0 0 1 2.916.52 6.003 6.003 0 0 1-5.395 4.972m0 0a6.726 6.726 0 0 1-2.749 1.35m0 0a6.772 6.772 0 0 1-3.044 0"
          />
        </svg>
        <span>ACM</span>
      </div>
    </div>
    <div class="w-full p-4">
      <ProgressBar
        :value="timeProgress"
        :showValue="true"
        :class="getProgressBarColor(timeProgress)"
      />
    </div>
    <div class="w-full p-4 flex items-center justify-between">
      <div>开始时间: {{ startLabel }}</div>
      <div
        :class="{
          'text-red-500 font-bold': currentTime < startMs,
        }"
      >
        {{ currentTime < startMs ? '距离开始: ' : '剩余时间: ' }}{{ remainingTime }}
      </div>
      <div>结束时间: {{ endLabel }}</div>
    </div>
  </div>
</template>

<style scoped>
.progress-20 ::v-deep(.p-progressbar-value) {
  background-color: #f56c6c !important;
}

.progress-40 ::v-deep(.p-progressbar-value) {
  background-color: #e6a23c !important;
}

.progress-60 ::v-deep(.p-progressbar-value) {
  background-color: #1989fa !important;
}

.progress-80 ::v-deep(.p-progressbar-value) {
  background-color: #10b981 !important;
}
</style>
