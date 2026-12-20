import { expect, test, type Page, type Route } from '@playwright/test';

const now = '2026-12-18T08:00:00Z';
const actor = {
  id: 7,
  username: 'creator',
  nickname: '比赛管理员',
  roles: [],
  password_initialized: true,
};
const contest = {
  id: 42,
  creator_id: 7,
  creator_nickname: '创建者昵称',
  creator_username: 'creator',
  title: '冬季赛',
  access_mode: 'public',
  is_visible: false,
  start_time: '2026-12-20T08:00:00Z',
  end_time: '2026-12-20T12:00:00Z',
  phase: 'upcoming',
  has_password: false,
  is_registered: false,
  participant_count: 0,
  can_manage: true,
  can_edit_core: true,
  server_time: now,
};

async function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  await route.fulfill({ status, json: { code, message: code, trace_id: 'v08c-e2e', data } });
}

async function session(page: Page, perms: string[] | null) {
  await page.route('**/api/users/me', (route) =>
    perms ? reply(route, { ...actor, perms }) : reply(route, null, 401, 'AUTH_UNAUTHORIZED'),
  );
  await page.route('**/api/notices**', (route) =>
    reply(route, { items: [], total: 0, page: 1, page_size: 5 }),
  );
}

test('contest administration lists creator names and updates visibility from a current detail snapshot', async ({
  page,
}) => {
  await session(page, ['contest:update']);
  let visible = false;
  let saved: Record<string, unknown> | undefined;
  let rejectNextUpdate = false;
  await page.route('**/api/admin/contests?*', (route) =>
    reply(route, {
      items: [
        { ...contest, is_visible: visible },
        {
          ...contest,
          id: 43,
          title: '用户名回退',
          creator_nickname: ' ',
          creator_username: ' fallback ',
        },
        { ...contest, id: 44, title: '空值回退', creator_nickname: '', creator_username: '' },
      ],
      total: 3,
      page: 1,
      page_size: 20,
    }),
  );
  await page.route('**/api/admin/contests/42', async (route) => {
    if (route.request().method() === 'GET') {
      return reply(route, {
        ...contest,
        is_visible: visible,
        description: '竞赛说明',
        problems: [],
        language_ids: [2],
        collaborators: [],
        hide_admin_in_rank: false,
        open_case_result: false,
        code_share: false,
      });
    }
    saved = route.request().postDataJSON() as Record<string, unknown>;
    if (rejectNextUpdate) {
      rejectNextUpdate = false;
      return reply(route, null, 403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
    }
    visible = saved.is_visible === true;
    return reply(route, null);
  });

  await page.goto('/admin/contests');
  await expect(
    page.getByRole('row', { name: /冬季赛/ }).getByRole('cell', { name: '创建者昵称' }),
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /用户名回退/ }).getByRole('cell', { name: 'fallback' }),
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /空值回退/ }).getByRole('cell', { name: '—', exact: true }),
  ).toBeVisible();
  const menu = page.locator('aside').getByRole('button', { name: '比赛管理' });
  await menu.press('Enter');
  await expect(page.locator('aside').getByRole('link', { name: '比赛列表' })).toHaveClass(
    /active-route/,
  );
  await menu.press('Space');
  await expect(page.locator('aside').getByRole('link', { name: '比赛列表' })).toBeHidden();
  const search = page.waitForRequest((request) => {
    const url = new URL(request.url());
    return (
      url.pathname === '/api/admin/contests' &&
      url.searchParams.get('keyword') === '冬季' &&
      url.searchParams.get('scope') === 'all'
    );
  });
  await page.getByPlaceholder('输入关键词').fill('冬季');
  await page.getByPlaceholder('输入关键词').press('Enter');
  await search;
  await expect(page.getByRole('link', { name: '冬季赛' })).toHaveAttribute('href', '/contests/42');
  const visibility = page
    .getByRole('row', { name: /冬季赛/ })
    .getByRole('button', { name: '修改比赛可见性' });
  await visibility.click();
  const confirm = page.getByRole('alertdialog');
  await expect(confirm).toContainText('将「冬季赛」设为可见');
  await confirm.getByRole('button', { name: '确认' }).click();
  await expect.poll(() => saved?.is_visible).toBe(true);
  expect(saved).toMatchObject({
    access_mode: 'public',
    description: '竞赛说明',
    is_visible: true,
    language_ids: [2],
    problems: [],
    title: '冬季赛',
  });
  await expect(visibility).toHaveAttribute('aria-pressed', 'true');

  rejectNextUpdate = true;
  await visibility.click();
  await page.getByRole('alertdialog').getByRole('button', { name: '确认' }).click();
  await expect(page.getByRole('alert')).toContainText('当前账号无权管理该资源');
  await expect(visibility).toHaveAttribute('aria-pressed', 'true');
});

test('contest administration routes reject guests and users without contest access', async ({
  page,
}) => {
  await session(page, null);
  await page.goto('/admin/contests');
  await expect(page).toHaveURL(/\/login\?redirect=\/admin\/contests$/);
  await session(page, []);
  await page.goto('/admin/contests');
  await expect(page).toHaveURL('/forbidden');
});

test('contest creation uses enabled languages, a selected lineup and the generated create contract', async ({
  page,
}) => {
  await session(page, ['contest:create', 'problem:view:all']);
  const language = { id: 2, name: 'C++ 17', description: 'C++', is_spj: false, sort_order: 0 };
  const problem = {
    id: 18,
    title: '序列求和',
    display_id: 'P1018',
    time_limit_ms: 1000,
    memory_limit_mb: 256,
    stack_limit_mb: 256,
    tags: [],
    ac_count: 0,
    submission_count: 0,
    visibility: 1,
    judge_mode: 'default',
    judge_version: 1,
  };
  await page.route('**/api/languages', (route) => reply(route, [language]));
  await page.route('**/api/admin/problems?*', (route) =>
    reply(route, { items: [problem], page: 1, page_size: 100, total: 1 }),
  );
  await page.route('**/api/tags**', (route) => reply(route, []));
  let created: Record<string, unknown> | undefined;
  await page.route('**/api/admin/contests?*', (route) =>
    reply(route, {
      items: [{ ...contest, id: 52, title: '新建竞赛', is_visible: true }],
      page: 1,
      page_size: 20,
      total: 1,
    }),
  );
  await page.route('**/api/admin/contests', async (route) => {
    if (route.request().method() !== 'POST') {
      return reply(route, { items: [], page: 1, page_size: 20, total: 0 });
    }
    created = route.request().postDataJSON() as Record<string, unknown>;
    return reply(route, { id: 52 }, 201);
  });
  await page.route('**/api/admin/contests/52', (route) =>
    reply(route, {
      ...contest,
      id: 52,
      title: '新建竞赛',
      is_visible: true,
      description: '',
      problems: [
        {
          problem_id: 18,
          display_seq: 0,
          time_limit_ms: 1000,
          memory_limit_mb: 256,
          stack_limit_mb: 256,
        },
      ],
      language_ids: [2],
      collaborators: [],
      hide_admin_in_rank: false,
      open_case_result: false,
      code_share: false,
    }),
  );
  await page.route('**/api/admin/contests/52/participants', (route) => reply(route, []));

  await page.goto('/admin/contests/new');
  await expect(page.locator('.p-breadcrumb')).toContainText('比赛管理');
  await expect(page.locator('.p-breadcrumb')).toContainText('创建比赛');
  await page.getByLabel('标题').fill('新建竞赛');
  await expect(page.getByLabel('C++ 17')).toBeChecked();
  const dateInputs = page.locator('.p-datepicker-input');
  await dateInputs.nth(0).click();
  await page.getByRole('gridcell', { name: '20', exact: true }).click();
  await page.keyboard.press('Escape');
  await dateInputs.nth(1).click();
  await page
    .locator('.p-datepicker-panel:visible')
    .last()
    .getByRole('gridcell', { name: '21', exact: true })
    .click();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: '点击编辑比赛题目' }).click();
  const lineup = page.getByRole('dialog', { name: '选择题目' });
  await lineup.getByRole('button', { name: '+ 添加题目' }).click();
  const picker = page.getByRole('dialog').last();
  await expect(picker.getByText('序列求和')).toBeVisible();
  await picker.getByRole('row', { name: /18 序列求和/ }).click();
  await picker.getByRole('button', { name: '保存', exact: true }).click();
  await expect(lineup.getByRole('cell', { name: '18' })).toBeVisible();
  await lineup.getByRole('spinbutton', { name: '时间限制 (ms)' }).fill('1500');
  await lineup.getByRole('spinbutton', { name: '时间限制 (ms)' }).press('Tab');
  await lineup.getByRole('button', { name: '保存' }).click();
  await page.locator('main').getByRole('button', { name: '保存', exact: true }).click();
  await expect.poll(() => created?.title).toBe('新建竞赛');
  expect(created).toMatchObject({
    access_mode: 'public',
    language_ids: [2],
    problems: [{ problem_id: 18, display_seq: 0, time_limit_ms: 1500 }],
    title: '新建竞赛',
  });
  await expect(page).toHaveURL('/admin/contests');
});

test('contest statistics bind summary and problem rows to API fields and leave unavailable regions empty', async ({
  page,
}) => {
  await session(page, ['contest:update']);
  await page.route('**/api/admin/contests/42/statistics', (route) =>
    reply(route, {
      registered_count: 24,
      active_submitter_count: 18,
      total_submissions: 73,
      total_ac: 9,
      problems: [
        {
          problem_id: 18,
          display_seq: 0,
          title: '序列求和',
          submission_count: 20,
          distinct_submitters: 12,
          ac_count: 8,
          wa_count: 7,
          re_count: 1,
          ce_count: 2,
          tle_count: 1,
          mle_count: 0,
          other_count: 1,
        },
      ],
    }),
  );
  await page.goto('/admin/contests/42/statistics');
  await expect(page.getByText('报名人数')).toBeVisible();
  await expect(page.getByText('24', { exact: true })).toBeVisible();
  await expect(page.getByRole('cell', { name: '序列求和' })).toBeVisible();
  await expect(page.getByText('40.00%', { exact: true })).toBeVisible();
  await expect(page.getByLabel('提交趋势图数据暂不可用')).toBeVisible();
  await expect(page.getByLabel('学生数据暂不可用')).toBeVisible();
  await expect(page.getByText('85%', { exact: true })).toHaveCount(0);
});

test('contest editing preserves confirmed settings and retries a partially rejected roster write', async ({
  page,
}) => {
  await session(page, ['contest:update']);
  const member = {
    user_id: 23,
    username: 'student23',
    nickname: '已有参赛者',
    student_no: '20230023',
  };
  const newMember = {
    user_id: 24,
    username: 'student24',
    nickname: '新参赛者',
    student_no: '20230024',
  };
  const detail = {
    ...contest,
    access_mode: 'protected',
    has_password: true,
    description: '竞赛说明',
    problems: [{ problem_id: 18, display_seq: 0 }],
    language_ids: [2],
    collaborators: [],
    hide_admin_in_rank: false,
    open_case_result: false,
    code_share: false,
  };
  await page.route('**/api/languages', (route) =>
    reply(route, [{ id: 2, name: 'C++ 17', description: 'C++', sort_order: 0 }]),
  );
  await page.route('**/api/admin/problems?*', (route) =>
    reply(route, { items: [], page: 1, page_size: 20, total: 0 }),
  );
  await page.route('**/api/tags**', (route) => reply(route, []));
  let coreWrites = 0;
  await page.route('**/api/admin/contests/42', (route) => {
    if (route.request().method() === 'GET') return reply(route, detail);
    coreWrites += 1;
    return reply(route, null);
  });
  let participantIds: number[] | undefined;
  let rosterWrites = 0;
  await page.route('**/api/admin/contests/42/participants', async (route) => {
    if (route.request().method() === 'GET')
      return reply(route, rosterWrites > 1 ? [member, newMember] : [member]);
    participantIds = (route.request().postDataJSON() as { user_ids: number[] }).user_ids;
    rosterWrites += 1;
    return rosterWrites === 1
      ? reply(route, null, 403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED')
      : reply(route, null);
  });
  await page.route('**/api/admin/contests/users/resolve', (route) =>
    reply(route, { matched: [newMember], unmatched_student_nos: [], unmatched_usernames: [] }),
  );
  await page.route('**/api/admin/contests/42/collaborators', (route) => reply(route, null));

  await page.goto('/admin/contests/42/edit');
  await expect(page.getByText('已有参赛者')).toBeVisible();
  await page.getByPlaceholder('每行输入一个用户名或学号').fill('20230024');
  const resolveRequest = page.waitForRequest((request) =>
    request.url().endsWith('/api/admin/contests/users/resolve'),
  );
  await page.getByRole('button', { name: '解析名单' }).click();
  expect((await resolveRequest).postDataJSON()).toEqual({
    usernames: [],
    student_nos: ['20230024'],
  });
  await expect(page.getByText('新参赛者')).toBeVisible();
  await page.locator('main').getByRole('button', { name: '保存', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('当前账号无权管理该资源');
  await expect(page.getByRole('status').filter({ hasText: '比赛设置已保存' })).toBeVisible();
  await expect(page.getByText('新参赛者')).toBeVisible();
  await page.locator('main').getByRole('button', { name: '保存', exact: true }).click();
  await expect.poll(() => rosterWrites).toBe(2);
  expect(participantIds).toEqual([24]);
  expect(coreWrites).toBe(1);
  await expect(page.getByText('已有参赛者')).toBeVisible();
});

test('contest collaborator can manage a roster without core-edit controls', async ({ page }) => {
  await session(page, ['contest:update']);
  await page.route('**/api/languages', (route) => reply(route, []));
  await page.route('**/api/admin/problems?*', (route) =>
    reply(route, { items: [], page: 1, page_size: 20, total: 0 }),
  );
  await page.route('**/api/tags**', (route) => reply(route, []));
  await page.route('**/api/admin/contests/42', (route) =>
    reply(route, {
      ...contest,
      access_mode: 'protected',
      has_password: true,
      can_manage: true,
      can_edit_core: false,
      description: '',
      problems: [],
      language_ids: [],
      collaborators: [],
      hide_admin_in_rank: false,
      open_case_result: false,
      code_share: false,
    }),
  );
  await page.route('**/api/admin/contests/42/participants', (route) => reply(route, []));

  await page.goto('/admin/contests/42/edit');
  await expect(page.getByPlaceholder('每行输入一个用户名或学号')).toBeVisible();
  await expect(page.getByRole('button', { name: '保存', exact: true })).toHaveCount(0);
  await expect(page.getByText('当前账号可管理参赛名单，但没有修改比赛设置的权限。')).toBeVisible();
  await expect(page.getByLabel('标题')).toBeDisabled();
  await expect(page.getByRole('button', { name: '保存名单', exact: true })).toBeVisible();
});
