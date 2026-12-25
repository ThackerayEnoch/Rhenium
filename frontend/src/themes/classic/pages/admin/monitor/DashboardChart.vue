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
  chartRows?: DashboardChartRow[];
  series: string[];
  kind: 'line' | 'bar';
  hideHeading?: boolean;
  footnote?: string;
}>();

const tabular = ref(false);
const container = ref<HTMLDivElement>();
const dark = ref(false);
let chart: EChartsType | undefined;
let resizeObserver: ResizeObserver | undefined;
let themeObserver: MutationObserver | undefined;

const palette = computed(() => dashboardPalette(dark.value));
const visualRows = computed(() => props.chartRows ?? props.rows);
const option = computed(() =>
  buildDashboardChartOption(props.kind, visualRows.value, props.series, dark.value),
);
const hasMissing = computed(() =>
  props.rows.some((row) => props.series.some((_, index) => !Number.isFinite(row.values[index]))),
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
  <section class="flex min-w-0 flex-1 flex-col">
    <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
      <div class="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
        <h3 v-if="!hideHeading" class="text-sm font-semibold text-color">{{ title }}</h3>
        <ul
          v-if="!tabular"
          class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-color"
          aria-label="图例"
        >
          <li v-for="(label, index) in series" :key="label" class="flex items-center gap-1.5">
            <span
              aria-hidden="true"
              class="w-3.5 border-t-2"
              :style="{
                borderColor: palette[index],
                borderStyle: strokes[index],
              }"
            ></span>
            {{ label }}
          </li>
        </ul>
        <span class="text-xs text-muted-color">
          单位：份<template v-if="hasMissing"> · 部分测量不可用</template>
        </span>
      </div>
      <Button
        :label="tabular ? '显示图表' : '显示数据表'"
        :aria-label="`${tabular ? '显示图表' : '显示数据表'}：${title}`"
        :aria-pressed="tabular"
        :aria-controls="tableId"
        :icon="tabular ? 'pi pi-chart-bar' : 'pi pi-table'"
        severity="secondary"
        size="small"
        text
        class="!px-2 !py-1 !text-xs"
        @click="tabular = !tabular"
      />
    </div>

    <div v-show="tabular" class="max-h-64 overflow-y-auto pr-1">
      <table :id="tableId" class="w-full table-fixed border-collapse text-left text-xs sm:text-sm">
        <caption class="sr-only">
          {{ title
          }}（单位：份）
        </caption>
        <thead>
          <tr class="border-b border-surface-200 dark:border-surface-700">
            <th scope="col" class="w-2/5 py-2 pr-2 font-semibold text-muted-color">
              {{ rowHeading }}
            </th>
            <th
              v-for="label in series"
              :key="label"
              scope="col"
              class="break-words px-1 py-2 text-right font-semibold text-muted-color"
            >
              {{ label }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="row in rows"
            :key="row.id"
            class="border-b border-surface-100 last:border-b-0 dark:border-surface-800"
          >
            <th scope="row" class="break-words py-2 pr-2 font-medium text-color">
              {{ row.label }}
            </th>
            <td
              v-for="(label, index) in series"
              :key="label"
              class="break-words px-1 py-2 text-right tabular-nums text-color"
            >
              {{ quantity(row.values[index]) }}
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <template v-if="!tabular">
      <div ref="container" class="relative h-60 w-full min-w-0" aria-hidden="true" />
      <p v-if="footnote" class="mt-2 text-xs text-muted-color">{{ footnote }}</p>
    </template>
  </section>
</template>
