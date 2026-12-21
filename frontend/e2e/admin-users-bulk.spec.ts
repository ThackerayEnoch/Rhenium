import { expect, test, type Page, type Route } from '@playwright/test';
import { utils, write } from 'xlsx';
import type { components } from '../src/api/generated/schema';

const account = {
  id: 42,
  username: 'fixture_bulk',
  nickname: '合成账号',
  password_initialized: true,
  roles: [],
  perms: ['user:create'],
};
type BulkRequest = components['schemas']['BatchImportUsersRequest'];

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, trace_id: 'fixture-bulk', data } });
}

async function isolate(page: Page) {
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => reply(route, null, 404),
  );
}

test('fixed mode sends no value and can recover when server configuration is unavailable', async ({
  page,
}) => {
  await isolate(page);
  await page.route('**/api/users/me', (route) => reply(route, account));
  const requests: BulkRequest[] = [];
  await page.route('**/api/admin/users/import', (route) => {
    const body: BulkRequest = route.request().postDataJSON();
    requests.push(body);
    return requests.length === 1
      ? reply(route, null, 400, 'INITIAL_PASSWORD_MODE_UNAVAILABLE')
      : reply(route, { created_count: 1, items: [{ user: account }] }, 201);
  });
  await page.goto('/admin/users/import?mode=generate');
  await page.getByPlaceholder('每行一个用户名').fill(account.username);
  const modes = page.getByRole('combobox', { name: '初始化方式' });
  await modes.selectOption('OWNER_DEFAULT');
  await expect(page.getByRole('checkbox', { name: '首次登录需要修改密码' })).toBeDisabled();
  await page.getByRole('button', { name: '预览并导入' }).click();
  const preview = page.getByRole('dialog');
  await expect(preview.getByText('固定初始密码', { exact: true })).toBeVisible();
  await preview.getByRole('button', { name: '确认导入' }).click();
  await expect(preview.getByRole('alert')).toContainText('固定初始密码模式不可用');
  const fixed = requests[0];
  expect(
    fixed?.initial_password_mode === 'OWNER_DEFAULT' &&
      fixed.need_change_password === true &&
      fixed.initial_password === undefined &&
      fixed.items.every((item) => item.password === undefined),
  ).toBe(true);
  await preview.getByRole('button', { name: '取消' }).click();
  await modes.selectOption('CUSTOM_UNIFORM');
  const input = page.getByLabel('统一初始密码');
  await expect(input).toHaveAttribute('type', 'password');
  const synthetic = ['Fixture', 'Value9', '!'].join('');
  await input.fill(synthetic);
  await page.getByRole('checkbox', { name: '首次登录需要修改密码' }).uncheck();
  await page.getByRole('button', { name: '预览并导入' }).click();
  await expect(preview.getByText(synthetic, { exact: true })).toHaveCount(0);
  await preview.getByRole('button', { name: '确认导入' }).click();
  const result = page.getByRole('dialog', { name: '导入结果' });
  await expect(result).toBeVisible();
  await expect(result.getByRole('button', { name: '下载账号 Excel' })).toBeEnabled();
  await expect(result.getByRole('button', { name: '复制账号 JSON' })).toBeEnabled();
  await expect(result.getByRole('button', { name: '下载随机初始值 Excel' })).toHaveCount(0);
  const custom = requests[1];
  expect(
    custom?.initial_password_mode === 'CUSTOM_UNIFORM' &&
      custom.need_change_password === false &&
      custom.initial_password === synthetic &&
      custom.items.every((item) => item.password === undefined),
  ).toBe(true);
  await expect(input).toHaveValue('');
});

for (const scenario of [
  {
    zone: 'America/New_York',
    clock: '2026-03-07T07:30:56Z',
    local: '2026-03-08T03:00',
    instant: '2026-03-08T07:00:00.000Z',
    adjusted: true,
  },
  {
    zone: 'America/New_York',
    clock: '2026-10-31T05:30:56Z',
    local: '2026-11-01T01:30',
    instant: '2026-11-01T05:30:00.000Z',
    adjusted: false,
  },
  {
    zone: 'Asia/Shanghai',
    clock: '2096-02-29T15:58:56Z',
    local: '2096-03-01T23:58',
    instant: '2096-03-01T15:58:00.000Z',
    adjusted: false,
  },
]) {
  test.describe(`${scenario.zone} ${scenario.local}`, () => {
    test.use({ timezoneId: scenario.zone });
    test('resolves calendar defaults and submits the previewed instant', async ({ page }) => {
      await page.clock.setFixedTime(new Date(scenario.clock));
      await isolate(page);
      await page.route('**/api/users/me', (route) => reply(route, account));
      let instant: string | undefined;
      await page.route('**/api/admin/users/import', (route) => {
        instant = route.request().postDataJSON().default_expire_at;
        return reply(route, { created_count: 1, items: [{ user: account }] }, 201);
      });
      await page.goto('/admin/users/import?mode=generate');
      const expiry = page.getByLabel('过期时间', { exact: true });
      await expect(expiry).toHaveValue(scenario.local);
      if (scenario.adjusted) {
        await expect(page.getByText(/首个有效分钟/)).toBeVisible();
        await expiry.fill('2026-03-08T02:30');
        await expect(page.getByRole('alert')).toContainText('本地时间无效');
        await page.getByRole('button', { name: '恢复默认到期' }).click();
      }
      await page.getByPlaceholder('每行一个用户名').fill(account.username);
      await page.getByRole('button', { name: '预览并导入' }).click();
      await page.getByRole('button', { name: '确认导入' }).click();
      const result = page.getByRole('dialog', { name: '导入结果' });
      await expect(result).toBeVisible();
      await expect(result.getByRole('button', { name: '下载随机初始值 Excel' })).toBeEnabled();
      expect(instant).toBe(scenario.instant);
    });
  });
}

test('a restricted session survives refresh, changes the password and returns after login', async ({
  page,
}) => {
  await isolate(page);
  let state: 'anonymous' | 'restricted' | 'released' = 'anonymous';
  let changed = false;
  await page.route('**/api/users/me', (route) => {
    if (state === 'anonymous') return reply(route, null, 401, 'AUTH_UNAUTHORIZED');
    if (state === 'restricted') return reply(route, null, 403, 'AUTH_FIRST_PASSWORD_REQUIRED');
    return reply(route, account);
  });
  await page.route('**/api/notices**', (route) => reply(route, { items: [], total: 0 }));
  await page.route('**/api/auth/login', (route) => {
    state = changed ? 'released' : 'restricted';
    return reply(route, {
      ...account,
      password_initialized: changed,
      first_password_required: !changed,
      perms: changed ? account.perms : [],
    });
  });
  await page.route('**/api/users/me/password/first', (route) => {
    changed = true;
    state = 'anonymous';
    return reply(route, null);
  });
  const fixture = ['Fixture', 'Browser9', '!'].join('');
  const login = async () => {
    await page.getByRole('textbox', { name: '用户名', exact: true }).fill(account.username);
    await page.locator('input[type=password]').fill(fixture);
    await page.getByRole('button', { name: '登录', exact: true }).click();
  };
  await page.goto('/admin/users/import?mode=generate');
  await expect(page).toHaveURL(/\/login\?/);
  await login();
  await expect(page).toHaveURL(/\/change-password\?/);
  await expect(page.getByRole('link', { name: '返回首页' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: '退出登录' })).toBeVisible();
  await page.reload();
  await expect(page.getByText('请更换初始密码，然后使用新密码重新登录。')).toBeVisible();
  await page.getByPlaceholder('新密码', { exact: true }).fill(fixture);
  await page.getByPlaceholder('确认新密码', { exact: true }).fill(fixture);
  await page.getByRole('button', { name: '修改密码' }).click();
  await expect(page).toHaveURL(/\/login\?.*passwordChanged=1/);
  await login();
  await expect(page).toHaveURL('/admin/users/import?mode=generate');
});

test('failed first change keeps the restricted form and cancel logs out', async ({ page }) => {
  await isolate(page);
  let restricted = true;
  let attempts = 0;
  let logouts = 0;
  await page.route('**/api/users/me', (route) =>
    restricted
      ? reply(route, null, 403, 'AUTH_FIRST_PASSWORD_REQUIRED')
      : reply(route, null, 401, 'AUTH_UNAUTHORIZED'),
  );
  await page.route('**/api/users/me/password/first', (route) => {
    expect(route.request().method()).toBe('PUT');
    attempts += 1;
    return reply(route, null, 400, 'BAD_REQUEST');
  });
  await page.route('**/api/auth/logout', (route) => {
    expect(route.request().method()).toBe('POST');
    logouts += 1;
    restricted = false;
    return reply(route, null);
  });
  await page.goto('/admin/users/import?mode=generate');
  await expect(page).toHaveURL(/\/change-password\?/);
  const replacement = ['Fixture', 'Replacement8', '!'].join('');
  await page.getByPlaceholder('新密码', { exact: true }).fill(replacement);
  await page.getByPlaceholder('确认新密码', { exact: true }).fill(replacement);
  await page.getByRole('button', { name: '修改密码' }).click();
  await expect(page.getByRole('alert')).toContainText('密码不符合要求，或当前密码不正确');
  expect(attempts).toBe(1);
  expect(logouts).toBe(0);
  await expect(page).toHaveURL(/\/change-password\?/);
  await expect(page.getByText('请更换初始密码，然后使用新密码重新登录。')).toBeVisible();
  await expect(page.getByRole('button', { name: '修改密码' })).toBeEnabled();
  await page.getByRole('button', { name: '退出登录' }).click();
  await expect(page).toHaveURL(/\/login\?/);
  expect(logouts).toBe(1);
  await page.reload();
  await expect(page.getByRole('button', { name: '登录', exact: true })).toBeVisible();
  expect(attempts).toBe(1);
});

for (const secondCount of [250, 251]) {
  test(`two workbooks with ${250 + secondCount} rows share the batch limit`, async ({ page }) => {
    await isolate(page);
    await page.route('**/api/users/me', (route) => reply(route, account));
    let writes = 0;
    await page.route('**/api/admin/users/import', (route) => {
      writes += 1;
      return reply(route, null, 400, 'VALIDATION_FAILED');
    });
    function workbook(name: string, firstId: number, count: number) {
      const book = utils.book_new();
      utils.book_append_sheet(
        book,
        utils.aoa_to_sheet([
          ['旧模板'],
          [],
          [],
          [],
          [],
          ...Array.from({ length: count }, (_, i) => ['', `u${firstId + i}`, '合成访客', 'A组']),
        ]),
        '导入',
      );
      const bytes: ArrayBuffer = write(book, { type: 'array', bookType: 'xlsx' });
      return {
        name,
        mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
        buffer: Buffer.from(bytes),
      };
    }
    await page.goto('/admin/users/import');
    await page
      .locator('input[type=file]')
      .setInputFiles([
        workbook('first.xlsx', 1000, 250),
        workbook('second.xlsx', 1250, secondCount),
      ]);
    await page.getByRole('button', { name: '解析文件' }).click();
    const preview = page.getByRole('dialog');
    await expect(preview.getByRole('cell', { name: 'u1000' })).toBeVisible();
    const confirm = preview.getByRole('button', { name: '确认导入' });
    if (secondCount === 250) {
      await expect(confirm).toBeEnabled();
      await preview.getByRole('button', { name: 'Last Page' }).click();
      await expect(preview.getByRole('cell', { name: 'u1499' })).toBeVisible();
    } else {
      await expect(preview.getByRole('alert')).toContainText('每批应包含 1–500 名用户');
      await expect(confirm).toBeDisabled();
    }
    expect(writes).toBe(0);
  });
}

test('an unconfirmed batch remains blocked without replaying creation', async ({ page }) => {
  await isolate(page);
  await page.route('**/api/users/me', (route) => reply(route, account));
  let attempts = 0;
  await page.route('**/api/admin/users/import', (route) => {
    attempts += 1;
    return route.abort('timedout');
  });
  await page.goto('/admin/users/import?mode=generate');
  await page.getByPlaceholder('每行一个用户名').fill(account.username);
  await page.getByRole('button', { name: '预览并导入' }).click();
  const confirm = page.getByRole('button', { name: '确认导入' });
  await confirm.click();
  await expect(page.getByRole('alert')).toContainText('未能确认创建结果');
  await expect(confirm).toBeDisabled();
  await expect(page.getByRole('dialog', { name: '导入结果' })).toHaveCount(0);
  expect(attempts).toBe(1);
});
