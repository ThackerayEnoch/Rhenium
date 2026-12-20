import { expect, test, type Page, type Route } from '@playwright/test';

const summary = {
  registered_count: 2,
  active_submitter_count: 1,
  total_submissions: 7,
  total_ac: 1,
  problems: [
    {
      problem_id: 42,
      display_seq: 0,
      title: '七组判决',
      submission_count: 7,
      distinct_submitters: 1,
      ac_count: 1,
      wa_count: 1,
      tle_count: 1,
      mle_count: 1,
      re_count: 1,
      ce_count: 1,
      other_count: 1,
    },
    {
      problem_id: 43,
      display_seq: 1,
      title: '零提交题',
      submission_count: 0,
      distinct_submitters: 0,
      ac_count: 0,
      wa_count: 0,
      tle_count: 0,
      mle_count: 0,
      re_count: 0,
      ce_count: 0,
      other_count: 0,
    },
  ],
  trend: [
    { start_at: '2026-12-20T00:00:00Z', end_at: '2026-12-20T01:00:00Z', submission_count: 3 },
    { start_at: '2026-12-20T01:00:00Z', end_at: '2026-12-20T02:00:00Z', submission_count: 4 },
  ],
};

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, message: code, data, trace_id: 'statistics' } });
}

async function session(page: Page, permission = 'contest:update') {
  await page.route('**/api/users/me', (route) =>
    reply(route, {
      id: 7,
      username: 'manager',
      nickname: '管理者',
      roles: [],
      perms: [permission],
      password_initialized: true,
    }),
  );
  await page.route('**/api/notices**', (route) =>
    reply(route, { items: [], page: 1, page_size: 5, total: 0 }),
  );
}

test('displays seven verdicts and the total in a keyboard-readable equivalent', async ({
  page,
}) => {
  await session(page, 'contest:view:all');
  let studentRequests = 0;
  await page.route('**/statistics/students?*', (route) => {
    studentRequests += 1;
    return reply(route, null, 403, 'PERM_FORBIDDEN');
  });
  await page.route('**/api/admin/contests/42/statistics', (route) =>
    reply(route, { ...summary, can_view_student_statistics: false }),
  );
  await page.goto('/admin/contests/42/statistics');
  for (const label of ['报名人数', '活跃提交人数', '总提交次数', '总通过数']) {
    await expect(page.getByText(label, { exact: true }).first()).toBeVisible();
  }
  await expect(page.getByRole('row', { name: /零提交题/ }).first()).toContainText('0.00%');
  const details = page.getByText('查看各题判决计数', { exact: true });
  await details.press('Enter');
  const table = page.getByRole('table', { name: '各题判决计数' });
  await expect(table.getByRole('columnheader')).toHaveText([
    '题目',
    'AC',
    'WA',
    'TLE',
    'MLE',
    'RE',
    'CE',
    '其他',
    '总数',
  ]);
  await expect(table.getByRole('row', { name: /七组判决/ }).getByRole('cell')).toHaveText([
    'A. 七组判决',
    '1',
    '1',
    '1',
    '1',
    '1',
    '1',
    '1',
    '7',
  ]);
  await expect(table.getByRole('row', { name: /零提交题/ }).getByRole('cell')).toHaveText([
    'B. 零提交题',
    '0',
    '0',
    '0',
    '0',
    '0',
    '0',
    '0',
    '0',
  ]);
  await page.getByText('查看各赛程区间提交次数（UTC）', { exact: true }).press('Enter');
  await expect(page.getByText(/00:00:00Z.*01:00:00Z.*不含结束时刻.*3 次/)).toBeVisible();
  await expect(page.getByText(/01:00:00Z.*02:00:00Z（UTC，含结束时刻.*4 次/)).toBeVisible();
  await expect(page.getByRole('heading', { name: '学生数据' })).toHaveCount(0);
  expect(studentRequests).toBe(0);
});

test('shows the verdict tooltip on the chart in the dark theme', async ({ page }) => {
  await session(page, 'contest:view:all');
  await page.addInitScript(() => {
    if (document.documentElement) document.documentElement.classList.add('app-dark');
    else
      document.addEventListener('DOMContentLoaded', () =>
        document.documentElement.classList.add('app-dark'),
      );
    const drawText = CanvasRenderingContext2D.prototype.fillText;
    CanvasRenderingContext2D.prototype.fillText = function (text, x, y, maxWidth) {
      if (this.canvas.getAttribute('aria-label') === '比赛各题判决分布') {
        const drawn = new Set(this.canvas.getAttribute('data-drawn-text')?.split('|') ?? []);
        drawn.add(text);
        this.canvas.setAttribute('data-drawn-text', [...drawn].join('|'));
      }
      if (maxWidth === undefined) drawText.call(this, text, x, y);
      else drawText.call(this, text, x, y, maxWidth);
    };
  });
  await page.route('**/api/admin/contests/42/statistics', (route) =>
    reply(route, { ...summary, can_view_student_statistics: false }),
  );
  await page.goto('/admin/contests/42/statistics');
  await expect(page.locator('html')).toHaveClass(/app-dark/);
  const chart = page.getByRole('img', { name: '比赛各题判决分布' });
  await expect(chart).toHaveAttribute('data-drawn-text', /MLE/);
  const size = await chart.boundingBox();
  if (!size) throw new Error('Missing verdict chart');
  await chart.hover({ position: { x: size.width * 0.3, y: size.height * 0.5 } });
  for (const text of [/A\. 七组判决/, /MLE：1/, /其他：1/, /总数：7/]) {
    await expect(chart).toHaveAttribute('data-drawn-text', text);
  }
});

test('separates paged student loading and retry from contest totals', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await session(page);
  await page.route('**/api/admin/contests/42/statistics', (route) =>
    reply(route, { ...summary, can_view_student_statistics: true }),
  );
  let rejected = false;
  let secondPage = false;
  await page.route('**/statistics/students?*', (route) => {
    const query = new URL(route.request().url()).searchParams;
    expect(query.get('page_size')).toBe('20');
    const requested = Number(query.get('page'));
    if (requested === 2 && !rejected) {
      rejected = true;
      return reply(route, null, 403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
    }
    secondPage = requested === 2;
    return reply(route, {
      page: requested,
      page_size: 20,
      total: 21,
      problem_count: 2,
      items: [
        {
          user_id: secondPage ? 201 : 100,
          username: secondPage ? null : 'manager',
          nickname: secondPage ? null : '管理者',
          solved_count: secondPage ? 0 : 1,
          submission_count: secondPage ? 0 : 7,
        },
      ],
    });
  });
  await page.goto('/admin/contests/42/statistics');
  const region = page.getByRole('region', { name: '学生数据' });
  const student = region.getByRole('row', { name: /100 manager 管理者/ });
  await expect(student.getByRole('cell', { name: '50.00%' })).toBeVisible();
  await region.getByRole('button', { name: /page 2/i }).click();
  await expect(region.getByRole('alert')).toContainText('无权管理该资源');
  await expect(student).toHaveCount(0);
  await expect(page.getByText('报名人数', { exact: true })).toBeVisible();
  await region.getByRole('button', { name: '重试学生数据' }).click();
  await expect(region.getByRole('row', { name: /201/ }).getByRole('cell')).toHaveText([
    '201',
    '—',
    '—',
    '0',
    '0.00%',
    '0',
  ]);
  expect(secondPage).toBe(true);
});

test('distinguishes a missing old contract from a successful empty student page', async ({
  page,
}) => {
  await session(page);
  let old = true;
  await page.route('**/api/admin/contests/42/statistics', (route) => {
    if (!old) return reply(route, { ...summary, trend: null, can_view_student_statistics: true });
    const { trend: _trend, ...withoutTrend } = summary;
    return reply(route, withoutTrend);
  });
  await page.route('**/statistics/students?*', (route) =>
    reply(route, { items: [], page: 1, page_size: 20, total: 0, problem_count: 0 }),
  );
  await page.goto('/admin/contests/42/statistics');
  await expect(page.getByLabel('学生数据暂不可用')).toBeVisible();
  await expect(page.getByLabel('提交趋势图数据暂不可用')).toBeVisible();
  old = false;
  await page.reload();
  await expect(page.getByRole('region', { name: '学生数据' })).toContainText('暂无学生数据');
  await expect(page.getByLabel('学生数据暂不可用')).toHaveCount(0);
});
