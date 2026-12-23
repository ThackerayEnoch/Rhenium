<script setup lang="ts">
import Button from 'primevue/button';
import { init, use, type EChartsType } from 'echarts/core';
import { BarChart, LineChart } from 'echarts/charts';
import { GridComponent, TooltipComponent } from 'echarts/components';
import { CanvasRenderer } from 'echarts/renderers';
import { computed, onMounted, onScopeDispose, ref, watch } from 'vue';
import { quantity } from '@/features/admin/monitorPresentation';
import {
  buildDashboardChartOption,
  dashboardPalette,
  strokes,
  type DashboardChartRow,
} from './dashboardChartOption';

use([LineChart, BarChart, GridComponent, TooltipComponent, CanvasRenderer]);

const props = defineProps<{
  title: string;
  tableId: string;
  rowHeading: string;
  rows: DashboardChartRow[];
  series: string[];
  kind: 'line' | 'bar';
}>();

const tabular = ref(false);
const container = ref<HTMLDivElement>();
const dark = ref(false);
let chart: EChartsType | undefined;
let resizeObserver: ResizeObserver | undefined;
let themeObserver: MutationObserver | undefined;

const palette = computed(() => dashboardPalette(dark.value));
const option = computed(() =>
  buildDashboardChartOption(props.kind, props.rows, props.series, dark.value),
);
const hasMissing = computed(() =>
  props.rows.some((row) => props.series.some((_, index) => !Number.isFinite(row.values[index]))),
);
const height = computed(() =>
  props.kind === 'line' ? 244 : Math.max(140, props.rows.length * 26 + 40),
);

function readTheme() {
  dark.value = document.documentElement.classList.contains('app-dark');
}

onMounted(() => {
  readTheme();
  if (typeof MutationObserver !== 'undefined') {
    themeObserver = new MutationObserver(readTheme);
    themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['class'],
    });
  }
});

function disposeChart() {
  resizeObserver?.disconnect();
  resizeObserver = undefined;
  chart?.dispose();
  chart = undefined;
}

watch(
  tabular,
  (showTable) => {
    if (showTable) disposeChart();
  },
  { flush: 'sync' },
);

watch(
  container,
  (element) => {
    disposeChart();
    if (!element) return;
    const instance = init(element);
    chart = instance;
    instance.setOption(option.value, { notMerge: true });
    if (typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver(() => {
        if (chart === instance && element.clientWidth && element.clientHeight) instance.resize();
      });
      resizeObserver.observe(element);
    }
  },
  { flush: 'post' },
);
watch(option, (next) => chart?.setOption(next, { notMerge: true }), { flush: 'post' });

onScopeDispose(() => {
  themeObserver?.disconnect();
  disposeChart();
});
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
      <div
        ref="container"
        class="relative w-full min-w-0"
        :style="{ height: `${height}px` }"
        aria-hidden="true"
      />
      <ul class="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted-color" aria-label="图例">
        <li v-for="(label, index) in series" :key="label" class="flex items-center gap-1">
          <span
            aria-hidden="true"
            class="w-4 border-t-2"
            :style="{
              borderColor: palette[index],
              borderStyle: strokes[index],
            }"
          ></span>
          {{ label }}
        </li>
      </ul>
    </template>
  </section>
</template>
