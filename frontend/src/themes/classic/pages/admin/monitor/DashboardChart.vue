<script setup lang="ts">
import Button from 'primevue/button';
import Chart, { type ChartData, type ChartOptions } from 'chart.js/auto';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { quantity } from '@/features/admin/monitorPresentation';
import { useLayout } from '@/themes/classic/layout/layout';

const props = defineProps<{
  title: string;
  tableId: string;
  rowHeading: string;
  rows: {
    id: string | number;
    label: string;
    axisLabel?: string;
    values: (number | null | undefined)[];
  }[];
  series: string[];
  kind: 'line' | 'bar';
}>();

const tabular = ref(false);
const canvas = ref<HTMLCanvasElement>();
let chart: Chart<'line' | 'bar', (number | null)[], string> | undefined;
const { isDarkTheme } = useLayout();
const dark = computed(
  () => isDarkTheme.value || document.documentElement.classList.contains('app-dark'),
);
const palette = computed(() =>
  dark.value ? ['#60a5fa', '#34d399', '#fb923c'] : ['#2563eb', '#117763', '#a74415'],
);
const hasMissing = computed(() =>
  props.rows.some((row) =>
    row.values.some((value) => typeof value !== 'number' || !Number.isFinite(value)),
  ),
);
const dashes = [[], [6, 4], [2, 3]];
const data = computed<ChartData<'line' | 'bar', (number | null)[], string>>(() => ({
  labels: props.rows.map((row) => row.label),
  datasets: props.series.map((label, index) => ({
    label,
    data: props.rows.map((row) => row.values[index] ?? null),
    backgroundColor: palette.value[index],
    borderColor: palette.value[index],
    borderDash: dashes[index],
    borderWidth: props.kind === 'line' ? 2 : 1,
    pointRadius: props.kind === 'line' ? 1 : 0,
  })),
}));
const options = computed<ChartOptions<'line' | 'bar'>>(() => {
  const color = dark.value ? '#b6c3d3' : '#475569';
  const grid = { color: dark.value ? '#344054' : '#e2e8f0' };
  return {
    responsive: true,
    maintainAspectRatio: false,
    animation: false,
    indexAxis: props.kind === 'bar' ? 'y' : 'x',
    scales: {
      x: {
        beginAtZero: props.kind === 'bar',
        grid,
        ticks:
          props.kind === 'line'
            ? {
                color,
                maxTicksLimit: 6,
                maxRotation: 0,
                callback: (value: number | string) => props.rows[Number(value)]?.axisLabel ?? value,
              }
            : { color, precision: 0 },
      },
      y: {
        beginAtZero: props.kind === 'line',
        grid,
        ticks: { color, precision: 0, autoSkip: props.kind === 'line' },
      },
    },
    plugins: { legend: { display: false } },
  };
});
const height = computed(() =>
  props.kind === 'line' ? 244 : Math.max(112, props.rows.length * 20 + 32),
);

// Draw only while the canvas is mounted. A permission change can clear it mid-refresh.
watch(
  [canvas, data, options, () => props.kind],
  ([element, data, options, type]) => {
    chart?.destroy();
    chart = element ? new Chart(element, { type, data, options }) : undefined;
  },
  { flush: 'post' },
);
onScopeDispose(() => chart?.destroy());
</script>

<template>
  <section class="min-w-0">
    <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
      <h3 class="text-sm font-semibold">{{ title }}</h3>
      <Button
        :label="tabular ? '显示图表' : '显示数据表'"
        :aria-label="`${tabular ? '显示图表' : '显示数据表'}：${title}`"
        :aria-pressed="tabular"
        :aria-controls="tableId"
        severity="secondary"
        size="small"
        text
        @click="tabular = !tabular"
      />
    </div>
    <p class="mb-2 text-xs text-muted-color">
      单位：份<template v-if="hasMissing"> · 部分测量不可用</template>
    </p>
    <table
      v-show="tabular"
      :id="tableId"
      class="w-full table-fixed border-collapse text-left text-xs sm:text-sm"
    >
      <caption class="sr-only">
        {{ title
        }}（单位：份）
      </caption>
      <thead>
        <tr class="border-b border-surface-200 dark:border-surface-700">
          <th scope="col" class="w-2/5 py-2 pr-2">{{ rowHeading }}</th>
          <th
            v-for="label in series"
            :key="label"
            scope="col"
            class="break-words px-1 py-2 text-right"
          >
            {{ label }}
          </th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="row in rows"
          :key="row.id"
          class="border-b border-surface-100 dark:border-surface-800"
        >
          <th scope="row" class="break-words py-2 pr-2 font-medium">{{ row.label }}</th>
          <td
            v-for="(label, index) in series"
            :key="label"
            class="break-words px-1 py-2 text-right tabular-nums"
          >
            {{ quantity(row.values[index]) }}
          </td>
        </tr>
      </tbody>
    </table>
    <template v-if="!tabular">
      <div class="relative min-w-0" :style="{ height: `${height}px` }" aria-hidden="true">
        <canvas ref="canvas"></canvas>
      </div>
      <ul class="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted-color" aria-label="图例">
        <li v-for="(label, index) in series" :key="label" class="flex items-center gap-1">
          <span
            aria-hidden="true"
            class="w-4 border-t-2"
            :style="{
              borderColor: palette[index],
              borderStyle: ['solid', 'dashed', 'dotted'][index],
            }"
          ></span>
          {{ label }}
        </li>
      </ul>
    </template>
  </section>
</template>
