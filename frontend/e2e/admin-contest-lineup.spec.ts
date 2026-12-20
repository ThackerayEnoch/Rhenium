import { expect, test, type Locator, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

const roster = [
  { problem_id: 18, display_seq: 0, time_limit_ms: 1700, memory_limit_mb: 256, stack_limit_mb: 96 },
  { problem_id: 31, display_seq: 1, time_limit_ms: 2100 },
];
const catalog = [
  { id: 18, title: '原题保留的较长标题允许换行' },
  { id: 31, title: '第二道原题' },
  { id: 55, title: '跨页新题' },
  { id: 57, title: '取消选择的题' },
];
const contest = {
  id: 42,
  title: '赛题管理',
  is_visible: true,
  start_time: '2026-12-20T08:00:00Z',
  end_time: '2026-12-20T10:00:00Z',
  access_mode: 'public',
  description: '',
  can_edit_core: true,
  can_manage: true,
  collaborators: [],
  language_ids: [2],
  hide_admin_in_rank: true,
  code_share: false,
  open_case_result: false,
  problems: roster,
};

function reply(route: Route, data: unknown) {
  return route.fulfill({ json: { code: 'OK', message: 'OK', data, trace_id: 'lineup' } });
}

async function setup(page: Page, source = contest) {
  const requests: URL[] = [];
  const writes: components['schemas']['SaveContestRequest'][] = [];
  await page.route('**/api/users/me', (route) =>
    reply(route, {
      id: 7,
      username: 'manager',
      nickname: '管理者',
      password_initialized: true,
      roles: [],
      perms: ['contest:update', 'contest:create', 'problem:view:all'],
    }),
  );
  await page.route('**/api/languages', (route) => reply(route, [{ id: 2, name: 'C++ 17' }]));
  await page.route('**/api/tags**', (route) => reply(route, [{ id: 6, name: '搜索测试' }]));
  await page.route('**/api/admin/contests/42/participants', (route) => reply(route, []));
  await page.route('**/api/contests/42/problems', (route) =>
    reply(
      route,
      catalog.slice(0, 2).map((row) => ({ problem_id: row.id, title: row.title })),
    ),
  );
  await page.route('**/api/admin/contests/42', (route) => {
    if (route.request().method() === 'GET') return reply(route, source);
    writes.push(route.request().postDataJSON());
    return reply(route, null);
  });
  await page.route('**/api/admin/problems?*', (route) => {
    const url = new URL(route.request().url());
    requests.push(url);
    const pageNumber = Number(url.searchParams.get('page'));
    return reply(route, {
      page: pageNumber,
      page_size: 20,
      total: 22,
      items: (pageNumber === 2 ? catalog.slice(2) : catalog.slice(0, 2)).map((row) => ({
        ...row,
        tags: [],
        submission_count: 0,
        ac_count: 0,
      })),
    });
  });
  return { requests, writes };
}

function select(dialog: Locator, id: number) {
  return dialog.getByRole('row', { name: new RegExp(`^${id} `) });
}

async function openLineup(page: Page) {
  await page.getByRole('button', { name: '点击编辑比赛题目' }).click();
  return page.getByRole('dialog', { name: '选择题目' });
}

async function openPicker(page: Page, lineup: Locator) {
  await lineup.getByRole('button', { name: '+ 添加题目' }).click();
  return page.getByRole('dialog', { name: '题目列表' });
}

test('keeps selection across filters and pages and prevents a cancelled picker from mutating the lineup', async ({
  page,
}) => {
  const { requests, writes } = await setup(page);
  await page.goto('/admin/contests/42/edit');
  const lineup = await openLineup(page);
  await expect(lineup.getByRole('cell', { name: catalog[0].title })).toBeVisible();
  await expect(lineup.getByRole('columnheader', { name: '难度' })).toHaveCount(0);
  const mainTitle = await lineup.getByRole('columnheader', { name: '标题' }).boundingBox();
  const limit = await lineup.getByRole('columnheader', { name: '时间限制 (ms)' }).boundingBox();
  expect(mainTitle?.width ?? 0).toBeGreaterThan(limit?.width ?? 0);

  let picker = await openPicker(page, lineup);
  await expect(picker.getByRole('columnheader', { name: '难度' })).toHaveCount(0);
  await expect(select(picker, 18)).toHaveAttribute('aria-selected', 'true');
  await expect(select(picker, 31)).toHaveAttribute('aria-selected', 'true');
  await picker.getByRole('combobox', { name: '题目标签' }).click();
  await page.getByRole('option', { name: '搜索测试' }).click();
  const query = picker.getByPlaceholder('输入关键词');
  await query.fill('跨页');
  await query.press('Enter');
  await picker.getByRole('button', { name: /page 2/i }).click();
  await expect(select(picker, 55)).toBeVisible();
  expect(requests.at(-1)?.searchParams.get('keyword')).toBe('跨页');
  expect(requests.at(-1)?.searchParams.get('tag_id')).toBe('6');
  await select(picker, 55).click();
  await expect(select(picker, 55)).toHaveAttribute('aria-selected', 'true');
  await picker.getByRole('button', { name: /page 1/i }).click();
  await select(picker, 31).click();
  await expect(select(picker, 31)).toHaveAttribute('aria-selected', 'false');
  await picker.getByRole('button', { name: '保存', exact: true }).click();
  await expect(lineup.getByRole('cell', { name: '跨页新题' })).toBeVisible();
  await expect(lineup.getByRole('cell', { name: '第二道原题' })).toHaveCount(0);

  picker = await openPicker(page, lineup);
  await expect(select(picker, 18)).toHaveAttribute('aria-selected', 'true');
  await expect(select(picker, 31)).toHaveAttribute('aria-selected', 'false');
  await picker.getByRole('button', { name: /page 2/i }).click();
  await expect(select(picker, 55)).toHaveAttribute('aria-selected', 'true');
  await select(picker, 55).click();
  await select(picker, 57).click();
  await picker.getByRole('button', { name: 'Close' }).click();
  await expect(lineup.getByRole('cell', { name: '跨页新题' })).toBeVisible();
  await expect(lineup.getByRole('cell', { name: '取消选择的题' })).toHaveCount(0);

  await page.setViewportSize({ width: 390, height: 844 });
  const time = lineup.getByRole('spinbutton', { name: '时间限制 (ms)' });
  await expect(time.first()).toHaveValue('1,700');
  await expect(time.last()).toHaveValue('');
  await time.last().fill('2500');
  await time.last().press('Tab');
  await expect(time.last()).toHaveValue('2,500');
  await lineup.getByRole('button', { name: '保存', exact: true }).click();
  await page.locator('main').getByRole('button', { name: '保存', exact: true }).click();
  await expect.poll(() => writes.length).toBe(1);
  expect(writes[0]?.problems).toHaveLength(2);
  expect(writes[0]?.problems[0]).toEqual(roster[0]);
  expect(writes[0]?.problems[1]).toMatchObject({
    problem_id: 55,
    display_seq: 1,
    time_limit_ms: 2500,
  });
  expect(writes[0]?.problems[1]?.memory_limit_mb ?? null).toBeNull();
  expect(writes[0]?.problems[1]?.stack_limit_mb ?? null).toBeNull();
});

test('rejects a hydrated duplicate sequence and an invalid limit before a write', async ({
  page,
}) => {
  const { writes } = await setup(page, {
    ...contest,
    problems: [roster[0], { ...roster[1], display_seq: 0, time_limit_ms: 90 }],
  });
  await page.goto('/admin/contests/42/edit');
  const save = page.locator('main').getByRole('button', { name: '保存', exact: true });
  await save.click();
  await expect(page.getByRole('alert')).toContainText('题号须从 0 连续排列');
  const open = page.getByRole('button', { name: '点击编辑比赛题目' });
  await expect(open).toBeFocused();
  const lineup = await openLineup(page);
  const sequences = lineup.getByRole('spinbutton', { name: '题号', exact: true });
  await sequences.nth(1).fill('1');
  await sequences.nth(1).press('Tab');
  await lineup.getByRole('button', { name: '保存', exact: true }).click();
  await expect(lineup.getByRole('alert')).toContainText('时间限制须为 100 至 30000');
  expect(writes).toHaveLength(0);
});
