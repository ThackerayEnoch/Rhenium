import { expect, test, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

const account = {
  id: 42,
  username: 'synthetic_user',
  nickname: '合成用户',
  email: 'fixture@example.invalid',
  student_no: '000042',
  avatar_url: '/api/uploads/avatar/fixture.png',
  profile: {
    school: '示例学校',
    major: '示例专业',
    real_name: '合成姓名',
    signature: `<strong>字面文本</strong> ${'长'.repeat(200)}`,
  },
  is_disabled: true,
  password_initialized: false,
  expire_at: '2025-04-07T01:20:00Z',
  created_at: '2024-01-02T03:04:00Z',
  updated_at: '2025-02-03T04:05:00Z',
  last_login_at: '2025-03-04T05:06:00Z',
  roles: [
    { code: 'admin', name: '管理员' },
    { code: 'user', name: '普通用户' },
  ],
} satisfies components['schemas']['AdminUserDto'];

function reply(route: Route, data: unknown, status = 200) {
  return route.fulfill({
    status,
    json: { code: status === 200 ? 'OK' : 'INTERNAL_ERROR', trace_id: 'synthetic-list', data },
  });
}

async function mockSession(page: Page, perms = ['user:view:all']) {
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => reply(route, null, 500),
  );
  await page.route('**/api/users/me', (route) =>
    reply(route, {
      id: 7,
      username: 'synthetic_operator',
      nickname: '测试值班员',
      roles: [],
      perms,
      password_initialized: true,
    }),
  );
}

test.use({ timezoneId: 'UTC' });

test('a list reader can inspect all account fields by keyboard and restore focus', async ({
  page,
}) => {
  await mockSession(page);
  await page.route('**/api/admin/users?**', (route) =>
    reply(route, { items: [account], total: 1, page: 1, page_size: 15 }),
  );
  await page.route('**/api/uploads/avatar/fixture.png', (route) => route.fulfill({ status: 404 }));
  await page.goto('/admin/users');
  const search = page.getByRole('button', { name: '搜索用户' });
  await search.focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  const trigger = page.getByRole('button', { name: '查看 synthetic_user 的详情' });
  await expect(trigger).toBeFocused();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: '用户详情' });
  await expect(dialog).toBeVisible();
  for (const value of [
    '42',
    account.username,
    account.nickname,
    account.email,
    account.student_no,
    account.avatar_url,
    ...Object.values(account.profile),
    '管理员（admin）',
    '普通用户（user）',
    '禁用',
    '已过期',
    '待初始化',
    '2024-01-02 03:04',
    '2025-02-03 04:05',
    '2025-03-04 05:06',
    '2025-04-07 01:20',
    'UTC',
    '头像不可用',
  ]) {
    await expect(dialog.getByText(value, { exact: true })).toBeVisible();
  }
  await expect(dialog.locator('strong')).toHaveCount(0);
  await expect(page.getByRole('button', { name: '编辑昵称' })).toHaveCount(0);
  await page.keyboard.press('Tab');
  await expect(dialog.locator(':focus')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
});

for (const width of [320, 375]) {
  test(`the account table and full detail fit a ${width}px viewport`, async ({ page }) => {
    await page.setViewportSize({ width, height: 740 });
    await mockSession(page, ['user:view:all', 'user:update', 'role:assign', 'role:view:all']);
    const invalidAvatar = 'https://invalid.example.invalid/avatar.png';
    const limited = {
      ...account,
      avatar_url: invalidAvatar,
      email: null,
      student_no: null,
      profile: {},
      roles: [],
      expire_at: null,
      last_login_at: null,
    };
    const protectedAccount = { ...account, id: 43, username: 'synthetic_admin' };
    await page.route('**/api/admin/users?**', (route) =>
      reply(route, { items: [protectedAccount, limited], total: 2, page: 1, page_size: 15 }),
    );
    const requestedAvatars: string[] = [];
    page.on('request', (request) => {
      if (request.resourceType() === 'image') requestedAvatars.push(request.url());
    });
    await page.goto('/admin/users');
    const scroll = page.getByRole('region', { name: '用户列表表格' });
    await expect(scroll).toBeVisible();
    const adminRow = page.getByRole('row').filter({ hasText: 'synthetic_admin' });
    await expect(adminRow.getByRole('button', { name: '编辑昵称' })).toHaveCount(0);
    await expect(adminRow.getByRole('button', { name: '设置用户组' })).toHaveCount(0);
    expect(await scroll.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
    const trigger = page.getByRole('button', { name: '查看 synthetic_user 的详情' });
    await trigger.click();
    const dialog = page.getByRole('dialog', { name: '用户详情' });
    for (const value of ['头像不可用', invalidAvatar, '无成功登录记录', '无角色', '长期有效']) {
      await expect(dialog.getByText(value, { exact: true })).toBeVisible();
    }
    await expect(dialog.getByText('未填写', { exact: true })).toHaveCount(6);
    await expect(dialog.locator('img, a')).toHaveCount(0);
    expect(requestedAvatars).not.toContain(invalidAvatar);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
    const bounds = await dialog.boundingBox();
    expect(bounds?.x).toBeGreaterThanOrEqual(0);
    expect((bounds?.x ?? width) + (bounds?.width ?? width)).toBeLessThanOrEqual(width);
    await page.keyboard.press('Escape');
    await expect(trigger).toBeFocused();
    await adminRow.getByRole('button', { name: '查看 synthetic_admin 的详情' }).click();
    const signature = dialog.getByText(account.profile.signature, { exact: true });
    await expect(signature).toBeVisible();
    expect(await signature.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(
      true,
    );
  });
}

test('write permissions alone do not expose the account list', async ({ page }) => {
  await mockSession(page, ['user:create', 'user:update']);
  const listRequests: string[] = [];
  page.on('request', (request) => {
    if (new URL(request.url()).pathname === '/api/admin/users') listRequests.push(request.url());
  });
  await page.goto('/admin/users');
  await expect(page).toHaveURL('/forbidden');
  await expect(page.getByRole('heading', { name: '访问被拒绝' })).toBeVisible();
  expect(listRequests).toEqual([]);
});

test('search resets pagination and a late page cannot replace the newest result', async ({
  page,
}) => {
  await mockSession(page);
  const queries: Record<string, string>[] = [];
  let replyToPageTwo: (() => void) | undefined;
  let emptyAttempts = 0;
  await page.route('**/api/admin/users?**', async (route) => {
    const query = Object.fromEntries(new URL(route.request().url()).searchParams);
    queries.push(query);
    if (query.page === '2') {
      await new Promise<void>((resolve) => {
        replyToPageTwo = resolve;
      });
      return reply(route, { items: [account], total: 16, page: 2, page_size: 15 });
    }
    if (query.keyword === 'none' && ++emptyAttempts === 1) return reply(route, null, 500);
    return reply(route, {
      items: query.keyword ? [] : [account],
      total: query.keyword ? 0 : 16,
      page: 1,
      page_size: 15,
    });
  });
  await page.goto('/admin/users');
  await page.getByRole('button', { name: 'Next Page' }).click();
  await expect(page.getByRole('status').filter({ hasText: '正在加载用户…' })).toBeVisible();
  await expect.poll(() => queries.length).toBe(2);
  await page.getByRole('textbox', { name: '用户关键词' }).fill('  none  ');
  await page.getByRole('button', { name: '搜索用户' }).click();
  await expect(page.getByRole('alert').getByRole('button', { name: '重试' })).toBeVisible();
  await page.getByRole('button', { name: '重试' }).click();
  await expect(page.getByText('没有匹配的用户。')).toBeVisible();
  const lateResponse = page.waitForResponse(
    (response) => new URL(response.url()).searchParams.get('page') === '2',
  );
  replyToPageTwo?.();
  await lateResponse;
  await expect(page.getByText('没有匹配的用户。')).toBeVisible();
  await expect(page.getByText(account.username)).toHaveCount(0);
  expect(queries).toEqual([
    { page: '1', page_size: '15' },
    { page: '2', page_size: '15' },
    { page: '1', page_size: '15', keyword: 'none' },
    { page: '1', page_size: '15', keyword: 'none' },
  ]);
});

test('the extracted create dialog still submits the existing request and refreshes the list', async ({
  page,
}) => {
  await mockSession(page, ['user:view:all', 'user:create']);
  let items: components['schemas']['AdminUserDto'][] = [];
  const created = { ...account, nickname: '新账号' };
  await page.route('**/api/admin/users?**', (route) =>
    reply(route, { items, total: items.length, page: 1, page_size: 15 }),
  );
  await page.route('**/api/admin/users', (route) => {
    items = [created];
    return route.fulfill({
      status: 201,
      json: { code: 'OK', trace_id: 'synthetic-create', data: created },
    });
  });
  await page.goto('/admin/users');
  await page.getByRole('button', { name: '+ 创建' }).click();
  const dialog = page.getByRole('dialog', { name: '新建用户' });
  const submit = dialog.getByRole('button', { name: '创建用户' });
  await expect(submit).toBeDisabled();
  await dialog.getByRole('textbox', { name: '用户名' }).fill(' synthetic_user ');
  await dialog.getByLabel('密码').fill('fixture-only-input-4!');
  await dialog.getByPlaceholder('输入显示名称').fill('新账号');
  await dialog.getByPlaceholder('name@example.com').fill('fixture@example.invalid');
  await dialog.getByPlaceholder('输入专业全称').fill('测试专业');
  const request = page.waitForRequest(
    (sent) => sent.method() === 'POST' && sent.url().endsWith('/api/admin/users'),
  );
  await submit.click();
  expect((await request).postDataJSON()).toEqual({
    username: 'synthetic_user',
    password: 'fixture-only-input-4!',
    nickname: '新账号',
    email: 'fixture@example.invalid',
    profile: { major: '测试专业' },
  });
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('cell', { name: '新账号' })).toBeVisible();
});
