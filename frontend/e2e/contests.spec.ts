import { expect, test, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';
import { mockOpenFeaturePolicy } from './fixtures/open-policy';

type Contest = components['schemas']['ContestOverviewDto'];
const user = {
  id: 7,
  username: 'alice',
  nickname: 'Alice',
  password_initialized: true,
  perms: [],
  roles: [],
};
const language = { id: 1, name: 'C++ 17' };
const now = Date.now();
const start = new Date(now - 120000).toISOString();
const end = new Date(now + 1800000).toISOString();
const initialContest: Contest = {
  id: 42,
  title: '春季竞赛',
  creator_id: 9,
  creator_username: 'organizer',
  creator_nickname: '比赛组织者',
  problem_count: 2,
  solved_count: 1,
  access_mode: 'public',
  description: '比赛说明 **正文**',
  is_visible: true,
  is_registered: true,
  can_manage: false,
  can_edit_core: false,
  can_join: false,
  has_password: false,
  participant_count: 4,
  phase: 'running',
  start_time: start,
  end_time: end,
  server_time: new Date(now).toISOString(),
  open_case_result: false,
  code_share: false,
  languages: [language],
};
const lineup = [
  {
    problem_id: 71,
    display_seq: 0,
    title: '第一道题',
    progress: 'attempted',
    submission_count: 8,
    ac_count: 2,
    time_limit_ms: 2200,
    memory_limit_mb: 128,
    stack_limit_mb: 32,
  },
  {
    problem_id: 72,
    display_seq: 1,
    title: '第二道题',
    progress: 'accepted',
    submission_count: 2,
    ac_count: 1,
    time_limit_ms: 1000,
    memory_limit_mb: 128,
    stack_limit_mb: 32,
  },
];
const record = {
  submit_id: 80,
  problem_id: 71,
  user_id: 7,
  language_id: 1,
  contest_id: 42,
  status: 0,
  time_ms: 4,
  memory_kb: 1024,
  code_bytes: 12,
  created_at: start,
};
const thread = {
  id: 100,
  contest_id: 42,
  user_id: 7,
  title: '输入格式疑问',
  status: 1,
  user_unread_count: 1,
  admin_unread_count: 0,
  last_message_at: start,
  created_at: start,
  updated_at: start,
};

function ok(route: Route, data: unknown, status = 200) {
  return route.fulfill({ status, json: { code: 'OK', message: 'ok', trace_id: 'e2e', data } });
}
function fail(route: Route, status: number, code: string) {
  return route.fulfill({ status, json: { code, message: 'fixture', trace_id: 'e2e' } });
}
async function mockContest(page: Page, initial: Partial<Contest> = {}, signedIn = true) {
  let authenticated = signedIn;
  const state = { ...initialContest, ...initial };
  await page.route('**/api/users/me', (route) =>
    authenticated ? ok(route, user) : fail(route, 401, 'AUTH_UNAUTHORIZED'),
  );
  await page.route('**/api/auth/login', (route) => {
    authenticated = true;
    return ok(route, user);
  });
  await page.route('**/api/contests?**', (route) =>
    ok(route, { items: [state], total: 31, page: 1, page_size: 30 }),
  );
  await page.route('**/api/contests/42', (route) => ok(route, state));
  await page.route('**/api/contests/42/problems', (route) => ok(route, lineup));
  await page.route('**/api/contests/42/problems/0', (route) =>
    ok(route, {
      ...lineup[0],
      description: '赛题正文',
      input_desc: '赛题输入',
      output_desc: '赛题输出',
      examples: [{ input: '1', output: '2' }],
      languages: [language],
    }),
  );
  await page.route('**/api/languages', (route) => ok(route, [language]));
  return state;
}

test('old contest hall keeps field positions and uses current search, navigation and paging', async ({
  page,
}) => {
  await mockContest(page);
  await page.goto('/contests');
  await expect(page.getByRole('columnheader')).toHaveText([
    '编号',
    '标题',
    '题目数',
    '完成进度',
    '开始时间',
    '结束时间',
    '状态',
    '开放',
    '作者',
  ]);
  const row = page.getByRole('row').filter({ hasText: '春季竞赛' });
  await expect(row.getByRole('cell').nth(2)).toHaveText('2');
  const progress = row.getByRole('progressbar', { name: '完成进度' });
  await expect(progress).toHaveAttribute('aria-valuenow', '50');
  await expect(progress).toHaveClass(/progress-40/);
  await expect(row.getByRole('cell').nth(8)).toHaveText('比赛组织者');
  await page.getByPlaceholder('请输入比赛名').fill('春季');
  const request = page.waitForRequest(
    (req) =>
      req.url().includes('/api/contests?') &&
      new URL(req.url()).searchParams.get('keyword') === '春季',
  );
  await page.getByPlaceholder('请输入比赛名').press('Enter');
  const search = await request;
  await search.response();
  const nextPage = page.locator('.p-paginator-next');
  await expect(nextPage).toBeEnabled();
  await nextPage.press('Enter');
  await expect(page).toHaveURL(/page=2/);
  await page.getByRole('link', { name: '春季竞赛' }).press('Enter');
  await expect(page.getByRole('heading', { name: '比赛简介' })).toBeVisible();
  await expect(page.getByText('完成题数').locator('..')).toHaveText('完成题数1');
  await expect(page.getByText('总题目数').locator('..')).toHaveText('总题目数2');
  await expect(page.getByText('作者', { exact: true }).locator('..')).toHaveText('作者比赛组织者');
  await expect(page.getByRole('link', { name: '比赛', exact: false }).first()).toHaveAttribute(
    'aria-current',
    'page',
  );
});

test('guest signs in and joins a protected contest, then sees server-owned membership', async ({
  page,
}) => {
  const state = await mockContest(
    page,
    {
      access_mode: 'protected',
      has_password: true,
      is_registered: false,
      can_join: true,
      description: null,
    },
    false,
  );
  let attempts = 0;
  await page.route('**/api/contests/42/join', (route) => {
    attempts += 1;
    expect(route.request().postDataJSON()).toEqual({
      password: attempts === 1 ? 'wrong' : 'correct',
    });
    if (attempts === 1) return fail(route, 403, 'CONTEST_PASSWORD_INVALID');
    Object.assign(state, { is_registered: true, can_join: false, description: '仅参赛者可见' });
    return ok(route, null);
  });
  await page.goto('/contests/42');
  await page.getByRole('button', { name: '验证加入' }).click();
  await expect(page).toHaveURL(/\/login\?redirect=/);
  await page.getByLabel('用户名').fill('alice');
  await page.getByLabel('密码').fill('secret');
  await page.getByRole('button', { name: '登录', exact: true }).click();
  await expect(page).toHaveURL('/contests/42');
  const password = page.getByPlaceholder('请输入竞赛访问密码');
  await password.fill('wrong');
  await page.getByRole('button', { name: '验证加入' }).press('Enter');
  await expect(page.getByText('竞赛口令错误。')).toBeVisible();
  await password.fill('correct');
  await page.getByRole('button', { name: '验证加入' }).press('Enter');
  await expect(page.getByText('仅参赛者可见')).toBeVisible();
  await expect(password).toHaveCount(0);
  expect(attempts).toBe(2);
});

test('upcoming contest locks participants and allows authorized staff to preview', async ({
  page,
}) => {
  const state = await mockContest(page, {
    phase: 'upcoming',
    start_time: new Date(now + 120000).toISOString(),
  });
  await page.goto('/contests/42');
  await expect(page.getByRole('heading', { name: '比赛简介' })).toBeVisible();
  await expect(page.getByText('题目列表', { exact: true })).toBeVisible();
  await expect(page.getByRole('link', { name: '题目列表' })).toHaveCount(0);
  await page.goto('/contests/42/problems');
  await expect(page.getByText('竞赛尚未开始。')).toBeVisible();
  expect(await page.getByText('第一道题').count()).toBe(0);
  state.can_manage = true;
  await page.reload();
  await expect(page.getByRole('link', { name: '第一道题' })).toHaveAttribute(
    'href',
    '/contests/42/problems/0',
  );
  await expect(page.getByText('已提交', { exact: true })).toBeVisible();
  await expect(page.getByText('AC', { exact: true })).toBeVisible();
});

test('sequence zero opens the contest statement and scopes the submit and cursor query', async ({
  page,
}) => {
  await mockOpenFeaturePolicy(page);
  await mockContest(page);
  await page.route('**/api/submissions', (route) => {
    expect(route.request().postDataJSON()).toEqual({
      contest_id: 42,
      problem_id: 71,
      language_id: 1,
      code: 'int main() {}',
    });
    return ok(route, { submit_id: 80, status: 0 });
  });
  await page.route('**/api/submissions?**', (route) => {
    expect(new URL(route.request().url()).searchParams.get('contest_id')).toBe('42');
    return ok(route, { items: [record], has_more: false });
  });
  await page.goto('/contests/42/problems/0');
  await expect(page.getByText('时间限制: 2.200 S')).toBeVisible();
  await expect(page.getByText('栈限制: 32MiB')).toBeVisible();
  await expect(page.getByRole('menubar').getByRole('link', { name: '题目' })).toHaveAttribute(
    'aria-current',
    'page',
  );
  await expect(page.getByText('题目提供者').locator('..')).toHaveText('题目提供者');
  await expect(page.getByText('是否AC').locator('..')).toHaveText('是否AC');
  await page.getByRole('button', { name: '提交解答' }).click();
  await page.locator('.cm-content').click();
  await page.keyboard.insertText('int main() {}');
  await page.getByRole('button', { name: '提交代码' }).click();
  await expect(page.getByRole('dialog', { name: '提交状态' }).getByText('Accepted')).toBeVisible();
  await page.getByRole('button', { name: '返回题目' }).click();
  await expect(page.getByRole('dialog', { name: '提交状态' })).toBeHidden();
  await page.getByRole('button', { name: '提交记录' }).click();
  await expect(page).toHaveURL('/contests/42/submissions?problem_id=71');
  await expect(page.getByRole('link', { name: 'P71' })).toHaveAttribute(
    'href',
    '/contests/42/problems/0',
  );
});

test('scoreboard keeps server order, refresh, and locate-me without roster export', async ({
  page,
}) => {
  await mockContest(page);
  let reads = 0;
  await page.route('**/api/contests/42/rank', (route) => {
    reads += 1;
    return ok(route, {
      server_time: start,
      problems: [{ problem_id: 71, display_seq: 0, title: '第一道题' }],
      rows: [
        {
          user_id: 9,
          solved_count: 1,
          total_penalty_mins: 45,
          problems: [
            { is_first_blood: true, is_solved: true, solved_time_mins: 5, wrong_tries: 2 },
          ],
        },
        {
          user_id: 7,
          solved_count: 1,
          total_penalty_mins: 60,
          problems: [
            { is_first_blood: false, is_solved: true, solved_time_mins: 20, wrong_tries: 2 },
          ],
        },
      ],
    });
  });
  await page.goto('/contests/42/rank');
  const rows = page.locator('tbody tr');
  await expect(rows.nth(0).getByRole('cell').nth(1)).toHaveText('9');
  await expect(rows.nth(1).getByRole('cell').nth(2)).toHaveText('');
  await expect(page.getByText('※1st')).toBeVisible();
  await expect(page.getByRole('button', { name: /导出/ })).toHaveCount(0);
  await page.getByRole('button', { name: '定位到我' }).press('Enter');
  await expect(rows.nth(1)).toHaveClass(/current-user-row/);
  await page.getByRole('button', { name: '刷新' }).click();
  await expect.poll(() => reads).toBe(2);
});

test('participant opens, posts and creates real clarification threads', async ({ page }) => {
  await mockContest(page);
  const messages = [
    {
      id: 1,
      thread_id: 100,
      sender_id: 7,
      is_from_admin: false,
      content: '请确认 **输入格式**',
      created_at: start,
    },
  ];
  await page.route(/\/api\/contests\/42\/clarifications(?:\?|$)/, (route) => {
    if (route.request().method() === 'POST') {
      expect(route.request().postDataJSON()).toEqual({ title: '新问题', content: '新会话内容' });
      return ok(route, { thread: { ...thread, id: 101, title: '新问题' }, messages: [] }, 201);
    }
    return ok(route, [thread]);
  });
  await page.route('**/api/contests/42/clarifications/100', (route) =>
    ok(route, { thread: { ...thread, user_unread_count: 0 }, messages }),
  );
  await page.route('**/api/contests/42/clarifications/101', (route) =>
    ok(route, { thread: { ...thread, id: 101, title: '新问题' }, messages: [] }),
  );
  await page.route('**/api/contests/42/clarifications/100/messages', (route) => {
    expect(route.request().postDataJSON()).toEqual({ content: '补充说明' });
    const message = { ...messages[0], id: 2, content: '补充说明' };
    messages.push(message);
    return ok(route, message, 201);
  });
  await page.goto('/contests/42/clarifications');
  await page.getByRole('link', { name: '输入格式疑问' }).press('Enter');
  const dialog = page.getByRole('dialog', { name: '答疑解惑' });
  await expect(dialog.locator('strong')).toHaveText('输入格式');
  await dialog.locator('.cm-content').fill('补充说明');
  await dialog.getByRole('button', { name: '发送消息' }).click();
  await expect(dialog.getByText('补充说明', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: '关闭答疑' }).press('Enter');
  await expect(dialog).toBeHidden();
  await page.getByRole('button', { name: '新建答疑' }).click();
  await dialog.getByRole('textbox', { name: '答疑标题' }).fill('新问题');
  await dialog.locator('.cm-content').fill('新会话内容');
  await dialog.getByRole('button', { name: '提交问题' }).click();
  await expect(page).toHaveURL('/contests/42/clarifications/101');
});

test('private and hidden contest outcomes keep participant content out of the page', async ({
  page,
}) => {
  await mockContest(page);
  await page.route('**/api/contests/43', (route) => fail(route, 403, 'CONTEST_ACCESS_DENIED'));
  await page.route('**/api/contests/44', (route) => fail(route, 404, 'CONTEST_NOT_FOUND'));
  const children: string[] = [];
  page.on('request', (request) => {
    if (/\/api\/contests\/(43|44)\//.test(request.url())) children.push(request.url());
  });
  await page.goto('/contests/43/rank');
  await expect(page.getByRole('heading', { name: '访问受限' })).toBeVisible();
  await expect(page.getByRole('link', { name: '返回比赛' })).toHaveAttribute('href', '/contests');
  await page.goto('/contests/44/problems');
  await expect(page.getByRole('alert')).toContainText('请求的内容不存在');
  expect(children).toEqual([]);
});

test('ended public competition can be reviewed and unauthorized thread stays hidden', async ({
  page,
}) => {
  await mockContest(page, { phase: 'ended', end_time: start, is_registered: false }, false);
  await page.goto('/contests/42/problems/0');
  await expect(page.getByRole('heading', { name: '第一道题' })).toBeVisible();
  await expect(page.getByRole('button', { name: '提交解答' })).toHaveCount(0);
  await page.goto('/contests/42/clarifications/99');
  await expect(page).toHaveURL(/\/login\?redirect=/);

  await mockContest(page);
  await page.route('**/api/contests/42/clarifications/99', (route) =>
    fail(route, 404, 'CLARIFICATION_NOT_FOUND'),
  );
  await page.goto('/contests/42/clarifications/99');
  await expect(page.getByRole('dialog')).toContainText('答疑会话不存在');
  await expect(page.getByRole('button', { name: '发送消息' })).toHaveCount(0);
});

test('mobile keyboard navigation opens and highlights the competition menu item', async ({
  page,
}) => {
  await mockContest(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/contests/42');
  const toggle = page.locator('.p-megamenu-button');
  const menu = page.getByRole('menubar', { name: '主导航' });
  await expect(menu).toBeHidden();
  await toggle.press('Enter');
  await expect(menu.getByRole('link', { name: '比赛' })).toHaveAttribute('aria-current', 'page');
  await menu.focus();
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/contests');
  await expect(menu).toBeHidden();
});

test('contest announcements resolve public author names and leave unavailable names blank', async ({
  page,
}) => {
  await mockContest(page);
  const base = { contest_id: 42, content: '**通知内容**', created_at: start, updated_at: start };
  await page.route('**/api/contests/42/announcements', (route) =>
    ok(route, [
      { ...base, id: 1, author_id: 7, title: '已知作者' },
      { ...base, id: 2, author_id: 9, title: '未知作者' },
    ]),
  );
  await page.route('**/api/users/7', (route) => ok(route, user));
  await page.route('**/api/users/9', (route) => fail(route, 404, 'USER_NOT_FOUND'));
  await page.goto('/contests/42/announcements');
  await expect(page.getByText('发布者: Alice', { exact: true })).toBeVisible();
  await expect(page.getByText('发布者:', { exact: true })).toBeVisible();
  await expect(page.getByRole('heading', { name: '发布新公告' })).toHaveCount(0);
});
