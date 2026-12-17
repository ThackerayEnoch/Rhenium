import { expect, test } from '@playwright/test';

const unauthorized = { code: 'AUTH_UNAUTHORIZED', message: 'Unauthorized', trace_id: 'e2e' };
const loginSummary = {
  code: 'OK',
  message: 'success',
  trace_id: 'e2e',
  data: {
    id: 7,
    username: 'alice',
    nickname: 'Alice',
    password_initialized: false,
    perms: [],
    roles: ['user'],
  },
};

async function mockAnonymousSession(page: import('@playwright/test').Page) {
  await page.route('**/api/users/me', (route) =>
    route.fulfill({
      status: 401,
      contentType: 'application/json',
      body: JSON.stringify(unauthorized),
    }),
  );
}

for (const viewport of [
  { width: 1920, height: 1080 },
  { width: 1440, height: 900 },
  { width: 1366, height: 768 },
  { width: 768, height: 1024 },
  { width: 390, height: 844 },
]) {
  test(`V02 classic shell renders without horizontal overflow at ${viewport.width}px`, async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await mockAnonymousSession(page);
    await page.setViewportSize(viewport);
    await page.goto('/');

    await expect(page.getByRole('heading', { name: 'Rhenium 在线评测系统' })).toBeVisible();
    await expect(page.getByText('业务页面尚未迁移')).toBeVisible();
    await expect(page.getByRole('link', { name: '登录' })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      viewport.width,
    );
    expect(errors).toEqual([]);
  });
}

test('guest route is redirected and external return targets are rejected', async ({ page }) => {
  await mockAnonymousSession(page);
  await page.goto('/change-password');
  await expect(page).toHaveURL(/\/login\?redirect=\/change-password$/);

  await page.goto('/login?redirect=https%3A%2F%2Fevil.test');
  await page.getByLabel('用户名').fill('alice');
  await page.getByLabel('密码').fill('secret');
  await page.route('**/api/auth/login', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(loginSummary),
    }),
  );
  await page.getByRole('button', { name: '登录' }).click();
  await expect(page).toHaveURL('/');
  await expect(page.getByText('欢迎，Alice。')).toBeVisible();
  await expect(page.getByText('请先设置个人登录密码。')).toBeVisible();
});

test('invalid login and closed registration show safe messages', async ({ page }) => {
  await mockAnonymousSession(page);
  await page.goto('/login');
  await page.route('**/api/auth/login', (route) =>
    route.fulfill({
      status: 401,
      contentType: 'application/json',
      body: JSON.stringify(unauthorized),
    }),
  );
  await page.getByLabel('用户名').fill('alice');
  await page.getByLabel('密码').fill('wrong');
  await page.getByRole('button', { name: '登录' }).click();
  await expect(page.getByRole('alert')).toContainText('用户名或密码不正确');

  await page.goto('/register');
  await page.route('**/api/auth/register', (route) =>
    route.fulfill({
      status: 403,
      contentType: 'application/json',
      body: JSON.stringify({ code: 'PERM_FORBIDDEN', message: 'private detail', trace_id: 'e2e' }),
    }),
  );
  await page.getByLabel('用户名').fill('newuser');
  await page.locator('#register-password').fill('strong');
  await page.locator('#register-confirm-password').fill('strong');
  await page.getByRole('button', { name: '注册' }).click();
  await expect(page.getByRole('alert')).toContainText('当前暂不开放注册');
  await expect(page.getByText('private detail')).toHaveCount(0);
});

test('registration success does not create a session and duplicate values are reported safely', async ({
  page,
}) => {
  await mockAnonymousSession(page);
  await page.route('**/api/auth/register', (route) =>
    route.fulfill({
      status: 201,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: {
          id: 9,
          username: 'newuser',
          nickname: 'New user',
          created_at: '2026-01-01T00:00:00Z',
        },
      }),
    }),
  );
  await page.goto('/register');
  await page.getByLabel('用户名').fill('newuser');
  await page.locator('#register-password').fill('strong');
  await page.locator('#register-confirm-password').fill('strong');
  await page.getByRole('button', { name: '注册' }).click();
  await expect(page.getByRole('status')).toContainText('请使用新账户登录');
  await expect(page).toHaveURL('/register');

  await page.route('**/api/auth/register', (route) =>
    route.fulfill({
      status: 409,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'USER_ALREADY_EXISTS',
        message: 'private detail',
        trace_id: 'e2e',
      }),
    }),
  );
  await page.goto('/register');
  await page.getByLabel('用户名').fill('newuser');
  await page.locator('#register-password').fill('strong');
  await page.locator('#register-confirm-password').fill('strong');
  await page.getByRole('button', { name: '注册' }).click();
  await expect(page.getByRole('alert')).toContainText('已被使用');
  await expect(page.getByText('private detail')).toHaveCount(0);
});

test('session restoration failure is not treated as logout and can be retried', async ({
  page,
}) => {
  let attempts = 0;
  await page.route('**/api/users/me', (route) => {
    attempts += 1;
    if (attempts === 1)
      return route.fulfill({
        status: 503,
        contentType: 'application/json',
        body: JSON.stringify({ code: 'SERVICE_UNAVAILABLE', message: 'private', trace_id: 'e2e' }),
      });
    return route.fulfill({
      status: 401,
      contentType: 'application/json',
      body: JSON.stringify(unauthorized),
    });
  });
  await page.goto('/');
  await expect(page.getByRole('button', { name: '重试' })).toBeVisible();
  await expect(page.getByText('无法确认登录状态')).toBeVisible();
  await page.getByRole('button', { name: '重试' }).click();
  await expect(page.getByRole('link', { name: '登录' })).toBeVisible();
  expect(attempts).toBe(2);
});

test('first password retains session, normal change signs out, and logout is available', async ({
  page,
}) => {
  await mockAnonymousSession(page);
  await page.route('**/api/auth/login', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(loginSummary),
    }),
  );
  await page.route('**/api/users/me/password/first', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ code: 'OK', message: 'success', trace_id: 'e2e' }),
    }),
  );
  await page.goto('/login');
  await page.getByLabel('用户名').fill('alice');
  await page.getByLabel('密码').fill('secret');
  await page.getByRole('button', { name: '登录' }).click();
  await page.getByRole('link', { name: '立即设置' }).click();
  await page.locator('#new-password').fill('new-strong');
  await page.locator('#confirm-new-password').fill('new-strong');
  await page.getByRole('button', { name: '设置密码' }).click();
  await expect(page.getByRole('status')).toContainText('当前登录状态保持有效');
  await expect(page.getByRole('link', { name: '账户安全' })).toBeVisible();

  await page.route('**/api/users/me/password', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ code: 'OK', message: 'success', trace_id: 'e2e' }),
    }),
  );
  await page.getByRole('link', { name: '账户安全' }).click();
  await page.getByLabel('当前密码').fill('new-strong');
  await page.locator('#new-password').fill('another-strong');
  await page.locator('#confirm-new-password').fill('another-strong');
  await page.getByRole('button', { name: '更新密码' }).click();
  await expect(page).toHaveURL('/login?passwordChanged=1');

  await page.route('**/api/auth/logout', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ code: 'OK', message: 'success', trace_id: 'e2e' }),
    }),
  );
  await page.route('**/api/auth/login', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(loginSummary),
    }),
  );
  await page.getByLabel('用户名').fill('alice');
  await page.getByLabel('密码').fill('another-strong');
  await page.getByRole('button', { name: '登录' }).click();
  await page.getByRole('button', { name: '退出' }).click();
  await expect(page.getByRole('link', { name: '登录' })).toBeVisible();
});

test('forbidden and unknown routes render explicit error states', async ({ page }) => {
  await mockAnonymousSession(page);
  await page.goto('/forbidden');
  await expect(page.getByText('403', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '返回首页' }).click();
  await expect(page).toHaveURL('/');

  await page.goto('/not-a-rhenium-route');
  await expect(page.getByText('404', { exact: true })).toBeVisible();
});
