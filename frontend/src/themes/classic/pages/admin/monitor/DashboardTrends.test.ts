import { expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick } from 'vue';
import PrimeVue from 'primevue/config';
import type { ChartConfiguration } from 'chart.js/auto';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import DashboardTrends from './DashboardTrends.vue';

const drawChart = vi.hoisted(() => vi.fn<(config: ChartConfiguration) => void>());

vi.mock('chart.js/auto', () => ({
  default: class {
    constructor(_canvas: HTMLCanvasElement, config: ChartConfiguration) {
      drawChart(config);
    }

    destroy() {}
  },
}));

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
    expect(drawChart.mock.calls[0]?.[0].data.labels).toEqual(labels);
    root.querySelector<HTMLButtonElement>('button[aria-controls="monitor-language-data"]')?.click();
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
