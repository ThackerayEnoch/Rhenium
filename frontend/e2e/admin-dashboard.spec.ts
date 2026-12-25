import { expect, test, type Page, type Route } from '@playwright/test';
import type { MonitorOverview, SystemHealth } from '../src/features/admin/monitorApi';

test.use({ timezoneId: 'Asia/Shanghai' });

const overview: MonitorOverview = {
  summary: {
    active_contest_count: 2,
    online_judgers: 1,
    online_users: 999,
    pending_queue_length: null,
    public_problems: 96,
    stuck_count: 3,
    today_accepted: 0,
    today_submissions: 0,
    total_accepted: 456,
    total_judgers: 1,
    total_problems: 120,
    total_submissions: 1037,
    total_users: 88,
    unresolved_error_count: 1,
  },
  hourly_trend: Array.from({ length: 24 }, (_, hour) => ({
    hour_start: new Date(Date.UTC(2026, 11, 20, 10 + hour)).toISOString(),
    submissions: [0, 3, 12, 9, 8, 4, 1, 0][hour % 8],
    accepted: [0, 2, 5, 5, 3, 2, 0, 0][hour % 8],
    system_errors: hour % 6 === 2 ? 1 : 0,
  })),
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
  today_languages: [],
  active_contests: [
    {
      contest_id: 12,
      title: '冬季算法训练赛',
      end_time: '2026-12-21T09:00:00Z',
      remaining_secs: 960,
      pending_submissions: 2,
      unread_clarifications: 0,
    },
    {
      contest_id: 18,
      title: '数据结构实验测评',
      end_time: '2026-12-21T12:00:00Z',
      remaining_secs: 11760,
      pending_submissions: 0,
      unread_clarifications: 3,
    },
  ],
};

const receivedOverview: MonitorOverview = {
  ...overview,
  summary: { ...overview.summary, today_submissions: 12, today_accepted: 6 },
  today_verdicts: {
    ...overview.today_verdicts,
    accepted: 6,
    wrong_answer: 4,
    time_limit_exceeded: 2,
  },
  today_languages: [
    { language_id: 2, language_name: 'C++ 17', submission_count: 7, accepted_count: 4 },
    { language_id: 7, language_name: 'Python 3', submission_count: 5, accepted_count: 2 },
  ],
};

const health: SystemHealth = {
  postgres: {
    healthy: true,
    latency_ms: 0,
    active_connections: 3,
    idle_connections: 1,
    total_connections: 4,
    max_connections: 100,
    database_size_bytes: 80 * 1024 ** 2,
    xact_commit: 640,
    xact_rollback: 0,
    cache_hit_ratio: 0.98,
  },
  redis: { healthy: false, error: 'redis probe failed' },
  rabbitmq: {
    healthy: true,
    queues: [
      { name: 'judge.task', messages: 2, consumers: 1 },
      { name: 'judge.result', messages: 0, consumers: 1 },
      { name: 'judge.task.dlq', messages: 0, consumers: 0 },
      { name: 'judge.result.dlq', messages: 0, consumers: 0 },
    ],
    dlq_messages_total: 0,
  },
  storage: {
    healthy: true,
    testcases_bytes: 24 * 1024 ** 2,
    testcases_files: 84,
    uploads_bytes: 64 * 1024,
    uploads_files: 4,
    truncated: true,
  },
  judgers: [
    {
      name_or_host: 'judger-01',
      reachable: true,
      latency_ms: 4,
      available_sandbox_permits: 0,
      extra_metrics: {
        max_concurrency: 8,
        active_tasks: 8,
        uptime_secs: 9200,
        go_judge_reachable: false,
        cpu_percent: 99,
        memory_used_mb: 512,
      },
    },
  ],
  api: {
    db_pool_idle: 3,
    db_pool_size: 8,
    uptime_secs: 7200,
    metrics: {
      total_requests: 1602,
      requests_5m: 60,
      status_2xx: 1570,
      status_4xx: 30,
      status_5xx: 1,
      errors_5xx_5m: 1,
      timeouts: 1,
      timeouts_5m: 0,
      latency_buckets: [7, 20, 32, 1],
    },
  },
};

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, message: code, trace_id: 'b4-dashboard', data } });
}

async function dashboardFixture(
  page: Page,
  { perms = ['monitor:view'], data = receivedOverview, system = health } = {},
) {
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      switch (new URL(route.request().url()).pathname) {
        case '/api/users/me':
          return reply(route, {
            id: 7,
            username: 'ops-admin',
            nickname: '运维管理员',
            roles: [],
            password_initialized: true,
            perms,
          });
        case '/api/admin/monitor/overview':
          return reply(route, data);
        case '/api/admin/monitor/system':
          return reply(route, system);
        case '/api/admin/monitor/errors':
          return reply(route, {
            items: [
              {
                id: 55,
                created_at: '2026-12-20T23:01:00Z',
                level: 'ERROR',
                is_resolved: false,
                service: 'judger',
                message: '沙箱探测失败',
              },
            ],
            has_more: false,
            unresolved_count: 1,
          });
        case '/api/admin/monitor/operation-logs':
          return reply(route, {
            items: [
              {
                id: 63,
                created_at: '2026-12-20T23:00:00Z',
                op_type: 'notice.create',
                summary: '发布维护公告',
                username: 'ops-admin',
                user_id: 7,
                is_success: true,
              },
            ],
            has_more: false,
          });
        case '/api/admin/monitor/stuck-submissions':
          return reply(route, [
            {
              id: 404,
              created_at: '2026-12-20T21:10:00Z',
              updated_at: '2026-12-20T21:11:00Z',
              judge_version: 1,
              status: 7,
              problem_id: 8,
              problem_display_id: 'P1008',
              username: 'student',
              user_id: 88,
              stuck_secs: 403,
              language_name: 'C++ 17',
            },
          ]);
        default:
          return reply(route, null, 404, 'NOT_FOUND');
      }
    },
  );
}

for (const width of [1440, 768, 390]) {
  for (const theme of ['light', 'dark']) {
    test(`dashboard fits ${width}px in ${theme} mode and exposes keyboard diagnostics`, async ({
      page,
    }, testInfo) => {
      await page.setViewportSize({ width, height: 900 });
      await page.clock.setFixedTime(new Date('2026-12-21T03:00:00Z'));
      if (theme === 'dark') {
        await page.addInitScript(() => {
          if (document.documentElement) document.documentElement.classList.add('app-dark');
          else
            document.addEventListener(
              'DOMContentLoaded',
              () => document.documentElement.classList.add('app-dark'),
              { once: true },
            );
        });
      }
      await dashboardFixture(page);
      await page.goto('/admin/dashboard');

      const dashboard = page.locator('.monitor-dashboard');
      const refresh = page.getByRole('button', { name: '刷新仪表盘' });
      const stuck = page.getByRole('button', { name: '卡住提交 3 份' });
      await expect(page.getByRole('heading', { name: '管理仪表盘' })).toBeVisible();
      await expect(page.getByText('冬季算法训练赛')).toBeVisible();
      await expect(page.getByText('进程可达 · 沙箱不可达')).toBeVisible();
      await expect(page.getByText('发布维护公告')).toBeVisible();
      await expect(page.locator('#nprogress')).toHaveCount(0);
      if (theme === 'dark') await expect(page.locator('html')).toHaveClass(/app-dark/);
      else await expect(page.locator('html')).not.toHaveClass(/app-dark/);
      await expect(dashboard).not.toContainText(/远程判题|CPU|999/);

      const widths = await dashboard.evaluate((element) => ({
        dashboard: element.scrollWidth <= element.clientWidth,
        main:
          !!element.parentElement &&
          element.parentElement.scrollWidth <= element.parentElement.clientWidth,
        document: document.documentElement.scrollWidth <= window.innerWidth,
      }));
      expect(widths).toEqual({ dashboard: true, main: true, document: true });
      await page.screenshot({
        path: testInfo.outputPath(`dashboard-${width}-${theme}.png`),
        animations: 'disabled',
      });
      await page.screenshot({
        path: testInfo.outputPath(`dashboard-${width}-${theme}-full.png`),
        animations: 'disabled',
        fullPage: true,
        style:
          'body:has(.monitor-dashboard) #app > div, body:has(.monitor-dashboard) #app > div > div { height: auto !important; overflow: visible !important; } main:has(.monitor-dashboard) { overflow: visible !important; }',
      });

      await refresh.focus();
      await page.keyboard.press('Tab');
      await expect(stuck).toBeFocused();
      expect(await stuck.evaluate((element) => getComputedStyle(element).outlineStyle)).toBe(
        'solid',
      );
      await page.keyboard.press('Enter');
      const dialog = page.getByRole('dialog', { name: '卡住提交' });
      await expect(dialog).toContainText('提交 #404');
      await expect(dialog.getByRole('button')).toHaveCount(1);
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
      await expect(stuck).toBeFocused();
      await page.keyboard.press('Space');
      await expect(dialog).toBeVisible();
      await page.keyboard.press('Escape');

      const showTrend = page.getByRole('button', { name: '显示数据表：近 24 小时' });
      await showTrend.focus();
      await page.keyboard.press('Enter');
      const trend = page.getByRole('table', { name: '近 24 小时（单位：份）' });
      await expect(trend.getByRole('row')).toHaveCount(25);
      await expect(trend.getByRole('row').nth(1)).toContainText('2026/12/20');
      await expect(trend.getByRole('row').last()).toContainText('2026/12/21');
      await page.getByRole('button', { name: '显示数据表：判定' }).click();
      await expect(
        page.getByRole('table', { name: '判定（单位：份）' }).getByRole('row'),
      ).toHaveCount(14);
      await page.getByRole('button', { name: '语言', exact: true }).click();
      await page.getByRole('button', { name: '显示数据表：语言' }).click();
      await expect(page.getByRole('table', { name: '语言（单位：份）' })).toContainText('C++ 17');
    });
  }
}

test('real zeros, missing measurements and unconfigured probes have distinct text', async ({
  page,
}) => {
  await dashboardFixture(page, {
    data: {
      ...overview,
      summary: {
        ...overview.summary,
        online_judgers: 0,
        total_judgers: 0,
        active_contest_count: 22,
      },
      active_contests: Array.from({ length: 20 }, (_, index) => ({
        contest_id: index + 1,
        title: `公开训练赛 ${index + 1}`,
        end_time: '2026-12-21T09:00:00Z',
        remaining_secs: 960,
        pending_submissions: 0,
        unread_clarifications: 0,
      })),
    },
    system: {
      ...health,
      judgers: [],
      rabbitmq: { healthy: false, queues: [], dlq_messages_total: 0 },
    },
  });
  await page.goto('/admin/dashboard');

  await expect(page.getByRole('group', { name: '今日提交' })).toContainText('0 份');
  await expect(page.getByRole('group', { name: '判题队列' })).toContainText('不可用');
  await expect(page.getByText('未配置探测', { exact: true })).toHaveCount(2);
  await expect(page.getByText('今日暂无提交')).toBeVisible();
  await expect(page.getByText('最多 20 场')).toBeVisible();
  const rabbit = page.getByRole('region', { name: 'RabbitMQ' });
  await expect(rabbit).toContainText('队列无法测量');
  await expect(rabbit).not.toContainText('0 条');
  const postgres = page.getByRole('region', { name: 'PostgreSQL' });
  await expect(postgres).toContainText('0 ms');
  await postgres.getByText('查看详情').click();
  await expect(postgres).toContainText('80 MiB');
});

test('dashboard clears all panels after permission is revoked', async ({ page }) => {
  const uncaught: string[] = [];
  page.on('pageerror', (error) => uncaught.push(error.message));
  await dashboardFixture(page);
  let revoked = false;
  await page.route('**/api/admin/monitor/system', (route) =>
    revoked ? reply(route, null, 403, 'PERM_FORBIDDEN') : reply(route, health),
  );
  await page.goto('/admin/dashboard');
  await expect(page.getByText('冬季算法训练赛')).toBeVisible();
  revoked = true;

  await page.getByRole('button', { name: '刷新仪表盘' }).click();
  await expect(page.getByText('没有权限查看管理仪表盘。')).toBeVisible();
  await expect(page.getByText('冬季算法训练赛')).toHaveCount(0);
  await expect(page.getByText('发布维护公告')).toHaveCount(0);
  expect(uncaught).toEqual([]);
});

test('direct access without monitor permission does not fetch dashboard metrics', async ({
  page,
}) => {
  await dashboardFixture(page, { perms: ['notice:view'] });
  const monitorRequests: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('/api/admin/monitor/')) monitorRequests.push(request.url());
  });
  await page.goto('/admin/dashboard');

  await expect(page).toHaveURL(/\/forbidden$/);
  await expect(page.getByRole('heading', { name: '管理仪表盘' })).toHaveCount(0);
  expect(monitorRequests).toEqual([]);
});

test('failed health refresh keeps stale values and retries independently', async ({ page }) => {
  await dashboardFixture(page);
  let offline = false;
  let overviewRequests = 0;
  await page.route('**/api/admin/monitor/overview**', (route) => {
    overviewRequests += 1;
    return reply(route, receivedOverview);
  });
  await page.route('**/api/admin/monitor/system', (route) =>
    offline ? reply(route, null, 503, 'SERVICE_UNAVAILABLE') : reply(route, health),
  );
  await page.goto('/admin/dashboard');
  await expect(page.getByRole('region', { name: 'PostgreSQL' })).toBeVisible();

  offline = true;
  await page.getByRole('button', { name: '刷新仪表盘' }).click();
  await expect(page.getByRole('button', { name: '重试系统健康' })).toBeVisible();
  await expect(page.locator('.monitor-dashboard').getByRole('alert')).toContainText('数据已陈旧');
  await expect(page.getByRole('region', { name: 'PostgreSQL' })).toContainText('0 ms');
  const beforeRetry = overviewRequests;
  offline = false;
  await page.getByRole('button', { name: '重试系统健康' }).click();
  await expect(page.getByRole('button', { name: '重试系统健康' })).toHaveCount(0);
  expect(overviewRequests).toBe(beforeRetry);
});

test('stuck details retry independently and distinguish an empty result from failure', async ({
  page,
}) => {
  await dashboardFixture(page);
  let calls = 0;
  await page.route('**/api/admin/monitor/stuck-submissions**', (route) => {
    const query = new URL(route.request().url()).searchParams;
    expect(query.get('limit')).toBe('50');
    expect(query.get('threshold_secs')).toBe('300');
    expect(route.request().method()).toBe('GET');
    return ++calls === 1 ? reply(route, null, 503, 'SERVICE_UNAVAILABLE') : reply(route, []);
  });
  await page.goto('/admin/dashboard');
  const button = page.getByRole('button', { name: '卡住提交 3 份' });
  await expect(button).toBeVisible();
  expect(calls).toBe(0);
  await button.click();
  const dialog = page.getByRole('dialog', { name: '卡住提交' });
  await expect(dialog.getByRole('alert')).toContainText('请求失败');
  await expect(dialog.getByText('暂无卡住提交')).toHaveCount(0);
  await dialog.getByRole('button', { name: '重试卡住提交' }).click();
  await expect(dialog.getByText('暂无卡住提交')).toBeVisible();
});
