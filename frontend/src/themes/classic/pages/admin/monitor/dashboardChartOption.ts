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
  return dark ? ['#60a5fa', '#34d399', '#fb923c'] : ['#2563eb', '#10b981', '#d97706'];
}

export function buildDashboardChartOption(
  kind: 'line' | 'bar',
  rows: DashboardChartRow[],
  labels: string[],
  dark: boolean,
): ChartOption {
  const textColor = dark ? '#a1a1aa' : '#52525b';
  const splitLineColor = dark ? '#27272a' : '#e4e4e7';
  const palette = dashboardPalette(dark);
  const bar = kind === 'bar';
  const categories = rows.map((row) => row.label);

  const categoryAxis = {
    type: 'category' as const,
    data: categories,
    axisLine: { show: !bar, lineStyle: { color: splitLineColor } },
    axisTick: { show: false },
    axisLabel: {
      color: textColor,
      fontSize: 12,
      hideOverlap: true,
      interval: bar ? 0 : Math.max(0, Math.ceil(rows.length / 6) - 1),
      width: bar ? 88 : undefined,
      overflow: 'truncate' as const,
      formatter: (label: string, index: number) => rows[index]?.axisLabel ?? label,
    },
  };

  const valueAxis = {
    type: 'value' as const,
    minInterval: 1,
    splitNumber: bar ? 3 : 4,
    axisLine: { show: false },
    axisTick: { show: false },
    axisLabel: { color: textColor, fontSize: 11, hideOverlap: true },
    splitLine: { lineStyle: { color: splitLineColor, type: 'dashed' as const } },
  };

  return {
    animation: false,
    color: palette,
    grid: { top: 12, right: bar ? 40 : 14, left: bar ? 96 : 38, bottom: 26 },
    tooltip: {
      trigger: 'axis',
      renderMode: 'richText',
      confine: true,
      backgroundColor: dark ? '#18181b' : '#ffffff',
      borderColor: splitLineColor,
      borderWidth: 1,
      textStyle: { color: dark ? '#fafafa' : '#18181b', fontSize: 12 },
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
            barMaxWidth: 16,
            itemStyle: { borderRadius: [0, 6, 6, 0] },
            label: { show: true, position: 'right', color: textColor, fontSize: 11 },
          }
        : {
            name,
            data,
            type: 'line',
            smooth: 0.3,
            connectNulls: false,
            symbolSize: 5,
            lineStyle: { width: 2, type: strokes[index] },
            areaStyle: index === 0 ? { opacity: dark ? 0.14 : 0.1 } : { opacity: 0.04 },
          };
    }),
  };
}
