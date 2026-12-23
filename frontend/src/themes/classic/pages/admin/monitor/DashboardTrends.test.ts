import { expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick } from 'vue';
import PrimeVue from 'primevue/config';
import { buildDashboardChartOption } from './dashboardChartOption';
import DashboardChart from './DashboardChart.vue';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import DashboardTrends from './DashboardTrends.vue';

const { drawChart, dispose, resize } = vi.hoisted(() => ({
  drawChart: vi.fn<(option: ReturnType<typeof buildDashboardChartOption>) => void>(),
  dispose: vi.fn(),
  resize: vi.fn(),
}));

vi.mock('echarts/core', () => ({
  use: vi.fn(),
  init: () => ({ setOption: drawChart, dispose, resize }),
}));
vi.mock('echarts/charts', () => ({ LineChart: {}, BarChart: {} }));
vi.mock('echarts/components', () => ({ GridComponent: {}, TooltipComponent: {} }));
vi.mock('echarts/renderers', () => ({ CanvasRenderer: {} }));

it('displays friendly chart labels and preserves the lowercase unknown fallback', async () => {
  const data: MonitorOverview = {
    active_contests: [],
    hourly_trend: [],
    summary: {
      active_contest_count: 0,
      online_judgers: 0,
      online_users: 0,
      public_problems: 0,
      stuck_count: 0,
      today_accepted: 3,
      today_submissions: 8,
      total_accepted: 3,
      total_judgers: 0,
      total_problems: 0,
      total_submissions: 8,
      total_users: 0,
      unresolved_error_count: 0,
    },
    today_verdicts: {
      accepted: 0,
      cancelled: 0,
      compile_error: 0,
      compiling: 0,
      judging: 0,
      memory_limit_exceeded: 0,
      pending: 0,
      presentation_error: 0,
      runtime_error: 0,
      submitted_failed: 0,
      system_error: 0,
      time_limit_exceeded: 0,
      wrong_answer: 0,
    },
    today_languages: [
      { language_id: 5, language_name: 'C++ 11 With O2', submission_count: 3, accepted_count: 2 },
      { language_id: 7, language_name: 'C 11', submission_count: 2, accepted_count: 1 },
      { language_id: 19, language_name: 'unknown', submission_count: 2, accepted_count: 0 },
      { language_id: 37, language_name: 'Unknown', submission_count: 1, accepted_count: 0 },
    ],
  };
  const root = document.createElement('div');
  const app = createApp(DashboardTrends, { data, currentDay: true }).use(PrimeVue);
  app.mount(root);
  try {
    const labels = ['C++ With O2', 'C', '未知语言 #19', 'Unknown'];
    await nextTick();
    expect(drawChart).toHaveBeenCalledTimes(1);
    expect(drawChart.mock.calls[0]?.[0].yAxis).toMatchObject({ type: 'category', data: labels });
    root.querySelector<HTMLButtonElement>('button[aria-controls="monitor-language-data"]')?.click();
    expect(dispose).toHaveBeenCalledOnce();
    await nextTick();
    expect(
      Array.from(root.querySelectorAll('#monitor-language-data tbody th'), (cell) =>
        cell.textContent?.trim(),
      ),
    ).toEqual(labels);
  } finally {
    app.unmount();
  }
});

it('leaves gaps for missing values, including non-finite measurements, and preserves real zero', () => {
  const rows = [
    { id: 1, label: '00:00', values: [0] },
    { id: 2, label: '01:00', values: [null] },
    { id: 3, label: '02:00', values: [Number.NaN] },
    { id: 4, label: '03:00', values: [4] },
  ];
  expect(buildDashboardChartOption('line', rows, ['提交'], false).series).toEqual([
    expect.objectContaining({ type: 'line', connectNulls: false, data: [0, null, null, 4] }),
  ]);
});

it('redraws after a tabular toggle and disposes on unmount', async () => {
  drawChart.mockClear();
  dispose.mockClear();
  const root = document.createElement('div');
  const app = createApp(DashboardChart, {
    title: '趋势',
    tableId: 'test-series',
    rowHeading: '时间',
    rows: [{ id: 1, label: '00:00', values: [0] }],
    series: ['提交'],
    kind: 'line',
  }).use(PrimeVue);
  app.mount(root);
  try {
    await nextTick();
    expect(drawChart).toHaveBeenCalledOnce();
    const toggle = root.querySelector<HTMLButtonElement>('button');
    toggle?.click();
    expect(dispose).toHaveBeenCalledOnce();
    await nextTick();
    toggle?.click();
    await nextTick();
    expect(drawChart).toHaveBeenCalledTimes(2);
  } finally {
    app.unmount();
  }
  expect(dispose).toHaveBeenCalledTimes(2);
});
