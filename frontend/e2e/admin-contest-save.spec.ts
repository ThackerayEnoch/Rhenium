import { expect, test, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

const language = { id: 2, name: 'C++ 17', is_spj: false, sort_order: 0 };
const problem = {
  id: 18,
  title: '赛题一',
  visibility: 1,
  tags: [],
  submission_count: 0,
  ac_count: 0,
};
const detail = {
  id: 42,
  title: '原比赛',
  creator_id: 7,
  creator_nickname: '创建者',
  creator_username: 'creator',
  access_mode: 'protected',
  has_password: true,
  is_visible: true,
  start_time: '2026-10-05T01:00:00Z',
  end_time: '2026-10-05T03:30:00Z',
  phase: 'ended',
  is_registered: false,
  participant_count: 0,
  can_manage: true,
  can_edit_core: true,
  description: '比赛描述',
  language_ids: [2],
  problems: [{ problem_id: 18, display_seq: 0, time_limit_ms: 1600, stack_limit_mb: 256 }],
  collaborators: [{ user_id: 12, username: 'helper', nickname: '已有协助者' }],
  hide_admin_in_rank: false,
  code_share: true,
  open_case_result: true,
};

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, message: code, data, trace_id: 'test' } });
}

async function setup(page: Page) {
  await page.route('**/api/users/me', (route) =>
    reply(route, {
      id: 7,
      username: 'creator',
      nickname: '管理者',
      roles: [],
      perms: ['contest:create', 'contest:update'],
      password_initialized: true,
    }),
  );
  await page.route('**/api/languages', (route) => reply(route, [language]));
  await page.route('**/api/tags**', (route) => reply(route, []));
  await page.route('**/api/problems?*', (route) =>
    reply(route, { items: [problem], page: 1, page_size: 20, total: 1 }),
  );
  await page.route('**/api/admin/contests?*', (route) =>
    reply(route, { items: [], page: 1, page_size: 20, total: 0 }),
  );
}

async function selectProblem(page: Page) {
  await page.getByRole('button', { name: '点击编辑比赛题目' }).click();
  const lineup = page.getByRole('dialog', { name: '选择题目' });
  await lineup.getByRole('button', { name: '+ 添加题目' }).click();
  const picker = page.getByRole('dialog').last();
  const row = picker.getByRole('row', { name: /18 赛题一/ });
  await row.getByRole('cell', { name: '赛题一' }).click();
  await expect(row).toHaveAttribute('aria-selected', 'true');
  await picker.getByRole('button', { name: '保存', exact: true }).click();
  await expect(lineup.getByRole('cell', { name: '18', exact: true })).toBeVisible();
  await lineup.getByRole('button', { name: '保存', exact: true }).click();
  await expect(lineup).toHaveCount(0);
}

const save = (page: Page) =>
  page.locator('main').getByRole('button', { name: '保存', exact: true });

test.describe('fresh contest schedule', () => {
  test.use({ timezoneId: 'America/New_York' });

  for (const [scenario, now, start, end] of [
    ['DST change', '2026-03-08T06:37:00Z', '2026-03-08T06:00:00Z', '2026-03-08T08:00:00Z'],
    ['local midnight', '2026-03-06T04:37:00Z', '2026-03-06T04:00:00Z', '2026-03-06T06:00:00Z'],
  ])
    test(`saves once with a two-hour elapsed window across ${scenario}`, async ({ page }) => {
      await page.clock.install({ time: new Date(now) });
      await setup(page);
      const bodies: components['schemas']['CreateContestRequest'][] = [];
      await page.route('**/api/admin/contests', async (route) => {
        bodies.push(route.request().postDataJSON());
        await reply(route, { id: 52 }, 201);
      });
      await page.goto('/admin/contests/new');
      await page.getByLabel('标题').fill('换时比赛');
      await selectProblem(page);
      await save(page).evaluate((button) => {
        if (!(button instanceof HTMLButtonElement)) throw new Error('Missing save button');
        button.click();
        button.click();
      });
      await expect.poll(() => bodies.length, { timeout: 5000 }).toBe(1);
      expect(bodies[0]).toMatchObject({
        start_time: new Date(start).toISOString(),
        end_time: new Date(end).toISOString(),
        problems: [{ problem_id: 18, display_seq: 0 }],
      });
      await expect(page).toHaveURL('/admin/contests');
    });
});

test.use({ timezoneId: 'UTC' });

test('leaves invalid drafts unsent and focuses the first required field', async ({ page }) => {
  await setup(page);
  let writes = 0;
  await page.route('**/api/admin/contests', (route) => {
    writes += 1;
    return reply(route, { id: 52 }, 201);
  });
  await page.goto('/admin/contests/new');
  const title = page.getByLabel('标题');
  const languageBox = page.getByRole('checkbox', { name: language.name });
  const start = page.getByRole('combobox', { name: /开始时间/ });
  const end = page.getByRole('combobox', { name: /结束时间/ });
  const error = page.getByRole('alert');
  await expect(languageBox).toBeChecked();
  await save(page).click();
  await expect(error).toContainText('请输入有效的标题');
  await expect(title).toBeFocused();
  await title.fill('需要修正的比赛');

  const originalEnd = await end.inputValue();
  await end.fill(await start.inputValue());
  await end.press('Escape');
  await save(page).click();
  await expect(error).toContainText('结束时间必须晚于开始时间');
  await expect(end).toBeFocused();
  await end.fill('根本不是日期');
  await end.press('Escape');
  await save(page).click();
  await expect(error).toContainText('请输入有效的比赛结束时间');
  await expect(end).toBeFocused();
  await end.fill(originalEnd);
  await end.press('Escape');
  await languageBox.uncheck();
  await save(page).click();
  await expect(error).toContainText('请选择 1 至 50 种');
  await expect(page.locator('#contest-languages')).toBeFocused();

  await languageBox.check();
  await save(page).click();
  await expect(error).toContainText('比赛需选择 1 至 52 道题目');
  await expect(page.getByRole('button', { name: '点击编辑比赛题目' })).toBeFocused();
  await selectProblem(page);
  await page.getByRole('combobox', { name: '比赛权限' }).click();
  await page.getByRole('option', { name: '保护比赛' }).click();
  await save(page).click();
  await expect(error).toContainText('保护比赛必须设置密码');
  await expect(page.getByPlaceholder('密码')).toBeFocused();
  await expect(title).toHaveValue('需要修正的比赛');
  expect(writes).toBe(0);
});

for (const [status, code, message] of [
  [400, 'VALIDATION_FAILED', '输入未通过服务端校验'],
  [403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED', '当前账号无权管理该资源'],
  [0, '', '请求结果未确认，请检查网络并刷新相关列表'],
] as const) {
  test(`preserves the create draft after ${code || 'a lost response'}`, async ({ page }) => {
    await setup(page);
    let writes = 0;
    await page.route('**/api/admin/contests', (route) => {
      writes += 1;
      return status ? reply(route, null, status, code) : route.abort('failed');
    });
    await page.goto('/admin/contests/new');
    const title = page.getByLabel('标题');
    await title.fill('保留失败后的草稿');
    await selectProblem(page);
    await save(page).click();
    await expect(page.getByRole('alert')).toContainText(message);
    await expect(title).toHaveValue('保留失败后的草稿');
    await expect(page).toHaveURL('/admin/contests/new');
    expect(writes).toBe(1);
  });
}

test('copies the source instants and lineup but requires a new protected password', async ({
  page,
}) => {
  await setup(page);
  await page.route('**/api/admin/contests/42', (route) => reply(route, detail));
  await page.route('**/api/admin/contests/42/participants', (route) => reply(route, []));
  await page.route('**/api/contests/42/problems', (route) =>
    reply(route, [{ problem_id: 18, display_seq: 0, title: '赛题一' }]),
  );
  let submitted: components['schemas']['CreateContestRequest'] | undefined;
  await page.route('**/api/admin/contests', (route) => {
    submitted = route.request().postDataJSON();
    return reply(route, { id: 52 }, 201);
  });
  await page.goto('/admin/contests/new?copy=42');
  await expect(page.getByLabel('标题')).toHaveValue('原比赛');
  await expect(page.getByRole('combobox', { name: /开始时间/ })).toHaveValue('2026/10/05 01:00');
  await expect(page.getByRole('combobox', { name: /结束时间/ })).toHaveValue('2026/10/05 03:30');
  await page.getByRole('button', { name: '点击编辑比赛题目' }).click();
  const lineup = page.getByRole('dialog', { name: '选择题目' });
  await expect(lineup.getByRole('cell', { name: '赛题一' })).toBeVisible();
  await expect(lineup.getByRole('spinbutton', { name: '时间限制 (ms)' })).toHaveValue('1,600');
  await lineup.getByRole('button', { name: '保存', exact: true }).click();
  await save(page).click();
  await expect(page.getByRole('alert')).toContainText('保护比赛必须设置密码');
  expect(submitted).toBeUndefined();
  await page.getByPlaceholder('密码').fill('new-pass');
  await save(page).click();
  await expect(page).toHaveURL('/admin/contests');
  expect(submitted).toMatchObject({
    start_time: new Date(detail.start_time).toISOString(),
    end_time: new Date(detail.end_time).toISOString(),
    password: 'new-pass',
    problems: detail.problems,
    collaborator_ids: [12],
    hide_admin_in_rank: false,
    code_share: true,
    open_case_result: true,
  });
});

test('edit saves collapsed changes and only retries the failed collaborator write', async ({
  page,
}) => {
  await setup(page);
  let current = { ...detail };
  const core: components['schemas']['SaveContestRequest'][] = [];
  const collaborators: number[][] = [];
  await page.route('**/api/admin/contests/42', (route) => {
    if (route.request().method() === 'GET') return reply(route, current);
    const body = route.request().postDataJSON();
    core.push(body);
    current = { ...current, ...body };
    return reply(route, null);
  });
  await page.route('**/api/admin/contests/42/participants', (route) => reply(route, []));
  await page.route('**/api/admin/contests/42/collaborators', (route) => {
    collaborators.push(route.request().postDataJSON().user_ids);
    if (collaborators.length === 1)
      return reply(route, null, 403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
    current = { ...current, collaborators: [] };
    return reply(route, null);
  });
  await page.goto('/admin/contests/42/edit');
  await expect(page.getByLabel('标题')).toHaveValue('原比赛');
  const advanced = page.getByRole('button', { name: '高级设置' });
  await expect(advanced).toHaveAttribute('aria-expanded', 'false');
  await advanced.press('Enter');
  const hideAdmin = page.getByRole('switch', { name: /隐藏管理人员/ });
  await expect(hideAdmin).not.toBeChecked();
  await hideAdmin.check();
  const users = page.getByRole('combobox', { name: '协助用户' });
  await users.press('Enter');
  const existingUser = page.getByRole('option', { name: /已有协助者/ });
  await expect(existingUser).toHaveAttribute('aria-selected', 'true');
  await existingUser.click();
  await page.keyboard.press('Escape');
  await advanced.click();
  await save(page).click();
  await expect(page.getByRole('alert')).toContainText('当前账号无权管理该资源');
  await expect(page.getByRole('status').filter({ hasText: '比赛设置已保存' })).toBeVisible();
  await expect(advanced).toHaveAttribute('aria-expanded', 'true');
  await expect(hideAdmin).toBeChecked();
  expect(core).toHaveLength(1);
  expect(core[0]).toMatchObject({
    hide_admin_in_rank: true,
    start_time: new Date(detail.start_time).toISOString(),
    end_time: new Date(detail.end_time).toISOString(),
    problems: detail.problems,
    code_share: true,
    open_case_result: true,
  });
  expect(core[0]).not.toHaveProperty('password');
  await save(page).click();
  await expect(page.getByRole('status').filter({ hasText: '协助用户已保存' })).toBeVisible();
  expect(core).toHaveLength(1);
  expect(collaborators).toEqual([[], []]);
});

test('only retries roster writes that the server has not applied after partial success', async ({
  page,
}) => {
  await setup(page);
  const rosterOnly = { ...detail, can_edit_core: false };
  await page.route('**/api/admin/contests/42', (route) => {
    expect(route.request().method()).toBe('GET');
    return reply(route, rosterOnly);
  });
  const first = { user_id: 21, username: 'first', nickname: '第一位' };
  const second = { user_id: 22, username: 'second', nickname: '第二位' };
  const newcomer = { user_id: 23, username: 'newcomer', nickname: '新加入' };
  const roster = new Map([first, second].map((member) => [member.user_id, member]));
  const additions: number[][] = [];
  const removals: number[] = [];
  await page.route('**/api/admin/contests/42/participants', (route) => {
    if (route.request().method() === 'GET') return reply(route, [...roster.values()]);
    additions.push(route.request().postDataJSON().user_ids);
    roster.set(23, newcomer);
    return reply(route, null);
  });
  await page.route('**/api/admin/contests/42/participants/*', (route) => {
    const id = Number(new URL(route.request().url()).pathname.split('/').at(-1));
    removals.push(id);
    if (id === 22 && removals.length === 2) {
      return reply(route, null, 403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
    }
    roster.delete(id);
    return reply(route, null);
  });
  await page.route('**/api/admin/contests/users/resolve', (route) =>
    reply(route, { matched: [newcomer], unmatched_usernames: [], unmatched_student_nos: [] }),
  );
  await page.goto('/admin/contests/42/edit');
  await expect(page.getByRole('button', { name: '高级设置' })).toHaveCount(0);
  await page.getByRole('checkbox', { name: /第一位/ }).uncheck();
  await page.getByRole('checkbox', { name: /第二位/ }).uncheck();
  await page.getByPlaceholder('每行输入一个用户名或学号').fill('newcomer');
  await page.getByRole('button', { name: '解析名单' }).click();
  await expect(page.getByRole('checkbox', { name: /新加入/ })).toBeChecked();
  const saveRoster = page.getByRole('button', { name: '保存名单' });
  await saveRoster.click();
  await expect(page.getByRole('alert')).toContainText('当前账号无权管理该资源');
  await expect(page.getByRole('status').filter({ hasText: '已添加 1 名参赛者' })).toContainText(
    '已移除参赛者 21',
  );
  await saveRoster.click();
  await expect(page.getByRole('status').filter({ hasText: '已移除参赛者 22' })).toBeVisible();
  await expect(page.getByRole('checkbox', { name: /第二位/ })).toHaveCount(0);
  expect(additions).toEqual([[23]]);
  expect(removals).toEqual([21, 22, 22]);
});
