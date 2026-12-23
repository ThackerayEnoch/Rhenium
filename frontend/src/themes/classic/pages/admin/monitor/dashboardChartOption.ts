import type { BarSeriesOption, LineSeriesOption } from 'echarts/charts';
import type { GridComponentOption, TooltipComponentOption } from 'echarts/components';
import type { ComposeOption } from 'echarts/core';

export interface DashboardChartRow {
  id: string | number;
  label: string;
  axisLabel?: string;
  values: (number | null | undefined)[];
}

type ChartOption = ComposeOption<
  BarSeriesOption | LineSeriesOption | GridComponentOption | TooltipComponentOption
>;

export const strokes = ['solid', 'dashed', 'dotted'] as const;
export function dashboardPalette(dark: boolean) {
  return dark ? ['#60a5fa', '#34d399', '#fb923c'] : ['#2563eb', '#117763', '#a74415'];
}

export function buildDashboardChartOption(
  kind: 'line' | 'bar',
  rows: DashboardChartRow[],
  labels: string[],
  dark: boolean,
): ChartOption {
  const color = dark ? '#b6c3d3' : '#475569';
  const palette = dashboardPalette(dark);
  const bar = kind === 'bar';
  const categories = rows.map((row) => row.label);
  const categoryAxis = {
    type: 'category' as const,
    data: categories,
    axisLabel: {
      color,
      hideOverlap: true,
      interval: bar ? 0 : Math.max(0, Math.ceil(rows.length / 5) - 1),
      width: bar ? 68 : undefined,
      overflow: 'truncate' as const,
      formatter: (label: string, index: number) => rows[index]?.axisLabel ?? label,
    },
  };
  const valueAxis = {
    type: 'value' as const,
    minInterval: 1,
    splitNumber: bar ? 3 : 4,
    axisLabel: { color, hideOverlap: true },
    splitLine: { lineStyle: { color: dark ? '#344054' : '#e2e8f0' } },
  };

  return {
    animation: false,
    color: palette,
    grid: { top: 10, right: bar ? 36 : 12, left: bar ? 80 : 36, bottom: 26 },
    tooltip: {
      trigger: 'axis',
      renderMode: 'richText',
      confine: true,
      backgroundColor: dark ? '#1f2937' : '#ffffff',
      textStyle: { color },
      valueFormatter: (value) => (typeof value === 'number' ? String(value) : '不可用'),
    },
    xAxis: bar ? valueAxis : categoryAxis,
    yAxis: bar ? { ...categoryAxis, inverse: true } : valueAxis,
    series: labels.map((name, index): BarSeriesOption | LineSeriesOption => {
      const data = rows.map((row) => {
        const value = row.values[index];
        return typeof value === 'number' && Number.isFinite(value) ? value : null;
      });
      return bar
        ? {
            name,
            data,
            type: 'bar',
            barMaxWidth: 14,
            itemStyle: { borderRadius: [0, 4, 4, 0] },
            label: { show: true, position: 'right', color },
          }
        : {
            name,
            data,
            type: 'line',
            smooth: true,
            connectNulls: false,
            symbolSize: 4,
            lineStyle: { width: 2, type: strokes[index] },
            areaStyle: { opacity: 0.06 },
          };
    }),
  };
}
