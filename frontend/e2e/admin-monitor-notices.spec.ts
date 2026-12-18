import { expect, test, type Page, type Route } from '@playwright/test';

const actor = {
  id: 7,
  username: 'ops-admin',
  nickname: '运维管理员',
  roles: [],
  password_initialized: true,
};

const adminPermissions = [
  'monitor:view',
  'notice:view',
  'notice:manage',
  'problem:view:all',
  'problem:create',
  'problem:update:all',
  'problem:testcase:manage:all',
  'tag:manage',
  'judge:rejudge',
  'contest:view:all',
  'contest:create',
  'contest:update:all',
  'user:view:all',
  'user:create',
  'online:view',
  'online:delete',
  'login_log:view',
  'whitelist:view',
  'whitelist:manage',
  'role:view',
  'role:view:all',
  'perm:view',
];

async function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  await route.fulfill({ status, json: { code, message: code, trace_id: 'v08d-e2e', data } });
}

async function session(page: Page, perms: string[]) {
  await page.route('**/api/users/me', (route) => reply(route, { ...actor, perms }));
  await page.route('**/api/notices**', (route) =>
    reply(route, { items: [], page: 1, page_size: 5, total: 0 }),
  );
}

function overview() {
  return {
    active_contests: [],
    hourly_trend: [],
    summary: {
      active_contest_count: 2,
      online_judgers: 2,
      online_users: 18,
      pending_queue_length: 3,
      public_problems: 11,
      stuck_count: 4,
      today_accepted: 5,
      today_submissions: 8,
      total_accepted: 90,
      total_judgers: 3,
      total_problems: 15,
      total_submissions: 150,
      total_users: 28,
      unresolved_error_count: 1,
    },
    today_languages: [
      { accepted_count: 2, language_id: 1, language_name: 'C++ 17', submission_count: 4 },
    ],
    today_verdicts: {
      accepted: 5,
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
      wrong_answer: 3,
    },
  };
}

function systemHealth() {
  return {
    postgres: { healthy: true, latency_ms: 7, total_connections: 4 },
    redis: { healthy: true, redis_version: '7.2.1' },
    rabbitmq: { healthy: true, queues: [], dlq_messages_total: 0 },
    storage: {
      healthy: true,
      testcases_bytes: 12,
      testcases_files: 2,
      truncated: false,
      uploads_bytes: 18,
      uploads_files: 3,
    },
    judgers: [{ name_or_host: 'judge-1', reachable: true, extra_metrics: {} }],
    api: { db_pool_idle: 3, db_pool_size: 5, metrics: {}, uptime_secs: 3600 },
  };
}

function notice(overrides: Record<string, unknown> = {}) {
  return {
    id: 21,
    title: '维护公告',
    content: '系统将于周末维护。',
    author_id: 7,
    author: { id: 7, username: 'ops-admin', nickname: '运维管理员' },
    created_at: '2026-12-17T08:00:00Z',
    updated_at: '2026-12-17T09:00:00Z',
    is_visible: true,
    is_pinned: true,
    pin_priority: 2,
    ...overrides,
  };
}

test('monitor dashboard uses real overview, health, error details, and audit data', async ({
  page,
}) => {
  await session(page, adminPermissions);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.route('**/api/admin/monitor/overview**', (route) => reply(route, overview()));
  await page.route('**/api/admin/monitor/system', (route) => reply(route, systemHealth()));
  await page.route('**/api/admin/monitor/errors**', (route) =>
    reply(route, {
      has_more: false,
      items: [
        {
          id: 55,
          created_at: '2026-12-18T08:00:00Z',
          is_resolved: false,
          level: 'ERROR',
          message: '判题服务暂不可用',
          service: 'judger',
          trace_id: 'trace-55',
        },
      ],
      next_cursor: null,
      unresolved_count: 1,
    }),
  );
  await page.route('**/api/admin/monitor/errors/55', (route) =>
    reply(route, {
      id: 55,
      created_at: '2026-12-18T08:00:00Z',
      detail: '上游判题节点没有响应。',
      error_code: 'JUDGER_UNAVAILABLE',
      is_resolved: false,
      level: 'ERROR',
      message: '判题服务暂不可用',
      service: 'judger',
      trace_id: 'trace-55',
      context: { request_id: 'req-55' },
    }),
  );
  await page.route('**/api/admin/monitor/operation-logs**', (route) =>
    reply(route, {
      has_more: false,
      items: [
        {
          id: 91,
          created_at: '2026-12-18T08:10:00Z',
          is_success: true,
          op_type: 'notice.create',
          summary: '创建公告：维护公告',
          user_id: 7,
          username: 'ops-admin',
        },
      ],
      next_cursor: null,
    }),
  );

  await page.goto('/admin/dashboard');

  await expect(page.getByRole('banner').getByText('仪表盘', { exact: true })).toBeVisible();
  await expect(page.getByText('滞留提交')).toBeVisible();
  await expect(page.getByText('4', { exact: true }).first()).toBeVisible();
  await expect(page.getByText('Redis', { exact: true })).toBeVisible();
  await expect(page.getByText('判题服务暂不可用')).toBeVisible();
  await expect(page.getByText('创建公告：维护公告')).toBeVisible();
  await page.screenshot({ path: 'docs/screenshots/v08d/dashboard-1440.png', fullPage: true });
  await page.getByRole('button', { name: '查看错误 55' }).first().click();
  const detail = page.getByRole('dialog');
  await expect(detail).toContainText('上游判题节点没有响应。');
  await expect(detail).toContainText('req-55');
  await detail.getByRole('button', { name: '关闭' }).click();
  await expect(detail).toBeHidden();
  for (const width of [1024, 1023, 768, 767, 390]) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    await page.screenshot({
      path: `docs/screenshots/v08d/dashboard-${width}.png`,
      fullPage: true,
    });
  }
});

test('dashboard keeps healthy panels available when an overview request fails', async ({
  page,
}) => {
  await session(page, ['monitor:view']);
  await page.route('**/api/admin/monitor/overview**', (route) =>
    reply(route, null, 503, 'SERVICE_UNAVAILABLE'),
  );
  await page.route('**/api/admin/monitor/system', (route) => reply(route, systemHealth()));
  await page.route('**/api/admin/monitor/errors**', (route) =>
    reply(route, { has_more: false, items: [], next_cursor: null, unresolved_count: 0 }),
  );
  await page.route('**/api/admin/monitor/operation-logs**', (route) =>
    reply(route, { has_more: false, items: [], next_cursor: null }),
  );

  await page.goto('/admin/dashboard');

  await expect(page.getByRole('alert').first()).toContainText('请求失败');
  await expect(page.getByText('PostgreSQL', { exact: true }).first()).toBeVisible();
});

test('notice management preserves the legacy table and metadata while handling CRUD', async ({
  page,
}) => {
  await session(page, adminPermissions);
  await page.setViewportSize({ width: 1440, height: 900 });
  let current: ReturnType<typeof notice> | undefined = notice();
  let savedBody: Record<string, unknown> | undefined;
  let rejectUpdate = false;
  await page.route('**/api/admin/notices**', async (route) => {
    const method = route.request().method();
    if (method === 'GET') {
      return reply(route, {
        items: current ? [current] : [],
        page: 1,
        page_size: 10,
        total: current ? 1 : 0,
      });
    }
    if (method === 'POST') {
      const body = route.request().postDataJSON() as Record<string, unknown>;
      savedBody = body;
      current = notice({
        id: 22,
        title: body.title,
        content: body.content,
        is_pinned: false,
        pin_priority: 0,
      });
      return reply(route, current, 201);
    }
    if (method === 'PUT') {
      savedBody = route.request().postDataJSON() as Record<string, unknown>;
      if (rejectUpdate) return reply(route, null, 409, 'NOTICE_ALREADY_EXISTS');
      current = notice({ ...current, ...savedBody });
      return reply(route, current);
    }
    if (method === 'DELETE') {
      current = undefined;
      return reply(route, null);
    }
    return reply(route, null, 405, 'BAD_REQUEST');
  });

  await page.goto('/admin/notices');
  await expect(page.getByRole('cell', { name: '运维管理员' })).toBeVisible();
  await expect(page.getByRole('banner').getByText('公告管理', { exact: true })).toBeVisible();
  await expect(page.locator('aside').getByRole('link', { name: /公告管理/ })).not.toHaveClass(
    /active-route/,
  );
  await expect(page.getByRole('columnheader', { name: '最后更新人' })).toBeVisible();
  await page.screenshot({ path: 'docs/screenshots/v08d/notices-1440.png', fullPage: true });
  for (const width of [1024, 1023, 768, 767, 390]) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
    await page.screenshot({
      path: `docs/screenshots/v08d/notices-${width}.png`,
      fullPage: true,
    });
  }
  await page.setViewportSize({ width: 1440, height: 900 });

  await page.getByRole('button', { name: '新增通知' }).click();
  const createDialog = page.getByRole('dialog', { name: '新建通知' });
  await createDialog.getByPlaceholder('请输入标题').fill('新公告');
  await createDialog.getByRole('textbox').nth(1).fill('公告正文');
  await createDialog.getByRole('button', { name: '创建' }).click();
  await expect.poll(() => savedBody).toEqual({ title: '新公告', content: '公告正文' });
  await expect(createDialog).toBeHidden();

  await page
    .getByRole('row', { name: /新公告/ })
    .getByRole('button')
    .first()
    .click();
  const editDialog = page.getByRole('dialog', { name: '编辑通知' });
  await editDialog.getByPlaceholder('请输入标题').fill('新公告已更新');
  await editDialog.getByRole('textbox').nth(1).fill('新公告正文');
  rejectUpdate = true;
  await editDialog.getByRole('button', { name: '保存' }).click();
  await expect(editDialog.getByRole('alert')).toContainText('请求失败');
  await expect(editDialog).toBeVisible();
  await expect.poll(() => current?.is_pinned).toBe(false);

  rejectUpdate = false;
  await editDialog.getByRole('button', { name: '保存' }).click();
  await expect.poll(() => savedBody).toEqual({ title: '新公告已更新', content: '新公告正文' });
  await expect(editDialog).toBeHidden();
  await expect.poll(() => current?.is_pinned).toBe(false);

  await page
    .getByRole('row', { name: /新公告已更新/ })
    .getByRole('button')
    .nth(1)
    .click();
  await expect(page.getByRole('row', { name: /新公告已更新/ })).toHaveCount(0);
});

test('notice viewers can read the list but cannot see management actions', async ({ page }) => {
  await session(page, ['notice:view']);
  await page.route('**/api/admin/notices**', (route) =>
    reply(route, { items: [notice()], page: 1, page_size: 10, total: 1 }),
  );

  await page.goto('/admin/notices');

  await expect(page.getByText('维护公告')).toBeVisible();
  await expect(page.getByRole('button', { name: '新增通知' })).toHaveCount(0);
  await expect(page.locator('.p-datatable-tbody button')).toHaveCount(0);
});
