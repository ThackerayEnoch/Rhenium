import { expect, test } from '@playwright/test';
import type { Router } from 'vue-router';
import { mockOpenFeaturePolicy, mockRegistrationPolicy } from './fixtures/open-policy';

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
  await page.route('**/api/notices**', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: { items: [], page: 1, page_size: 5, total: 0 },
      }),
    }),
  );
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
  test(`V03 legacy portal renders without horizontal overflow at ${viewport.width}px`, async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await mockAnonymousSession(page);
    await page.setViewportSize(viewport);
    await page.goto('/');

    await expect(page.getByRole('heading', { name: '系统公告' })).toBeVisible();
    await expect(page.getByText('暂无公告')).toBeVisible();
    await expect(page.getByRole('img', { name: '济南大学在线测评系统' })).toBeVisible();
    await page.getByRole('button', { name: '打开用户菜单' }).click();
    await expect(page.getByRole('link', { name: '登录', exact: true })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      viewport.width,
    );
    expect(errors).toEqual([]);
  });
}

test('auth pages follow the legacy topbar and centered card structure', async ({ page }) => {
  await mockAnonymousSession(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/login');

  const header = page.locator('.layout-topbar');
  const card = page.getByRole('heading', { name: '欢迎来到 Rhenium!' }).locator('..');
  await expect(header).toBeVisible();
  await expect(card).toBeVisible();
  await expect(page.getByRole('heading', { name: '欢迎来到 Rhenium!' })).toBeVisible();
  await expect(page.getByPlaceholder('用户名(学号)')).toBeVisible();
  await expect(page.getByPlaceholder('密码')).toBeVisible();
  await expect(page.getByRole('button', { name: '注册新账户' })).toBeVisible();
  await expect(card.locator('.p-inputgroup')).toHaveCount(2);

  const headerBox = await header.boundingBox();
  const cardBox = await card.boundingBox();
  expect(headerBox?.height).toBe(56);
  expect(cardBox?.width).toBe(392);
  expect(Math.abs((cardBox?.x ?? 0) + (cardBox?.width ?? 0) / 2 - 720)).toBeLessThanOrEqual(1);
  expect(Math.abs((cardBox?.y ?? 0) + (cardBox?.height ?? 0) / 2 - 450)).toBeLessThanOrEqual(1);
  expect(await page.locator('footer').count()).toBe(0);

  await page.getByRole('button', { name: '切换深色模式' }).click();
  await expect(page.locator('html')).toHaveClass(/app-dark/);
  await page.getByRole('button', { name: '切换浅色模式' }).click();
  await expect(page.locator('html')).not.toHaveClass(/app-dark/);

  const help = page.getByRole('button', { name: '登录说明' });
  await help.press('Enter');
  await expect(page.getByRole('dialog')).toContainText('旧系统账户、密码和登录状态不会迁移');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(help).toBeFocused();
  await page.getByRole('button', { name: '注册新账户' }).click();
  await expect(page).toHaveURL('/register');
});

test('classic MegaMenu preserves route order, keyboard activation and mobile disclosure', async ({
  page,
}) => {
  await mockAnonymousSession(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/');

  const navigation = page.getByRole('menubar', { name: '主导航' });
  await expect(navigation.getByRole('menuitem')).toHaveText([
    '首页',
    '题目',
    '排行榜',
    '评测',
    '比赛',
    '反馈',
  ]);
  await navigation.focus();
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/problems');
  await expect(navigation.getByRole('link', { name: '题目' })).toHaveAttribute(
    'aria-current',
    'page',
  );

  await page.setViewportSize({ width: 390, height: 844 });
  const hamburger = page.locator('.p-megamenu-button');
  await expect(navigation).toBeHidden();
  await hamburger.press('Enter');
  await expect(navigation.getByRole('menuitem')).toHaveText([
    '首页',
    '题目',
    '排行榜',
    '评测',
    '比赛',
    '反馈',
  ]);
  await navigation.getByRole('link', { name: '排行榜' }).click();
  await expect(page).toHaveURL('/ranking');
  await expect(navigation).toBeHidden();

  await page.route('**/api/submissions?**', (route) =>
    route.fulfill({ json: { code: 'OK', data: { items: [], has_more: false } } }),
  );
  await hamburger.press('Enter');
  await navigation.focus();
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/submissions');
  await expect(navigation).toBeHidden();
  await hamburger.press('Enter');
  await expect(navigation.getByRole('link', { name: '评测' })).toHaveAttribute(
    'aria-current',
    'page',
  );
  await hamburger.press('Enter');

  const account = page.getByRole('button', { name: '打开用户菜单' });
  await account.press('Space');
  await expect(account).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByRole('link', { name: '注册', exact: true })).toBeVisible();
  await account.press('Escape');
  await expect(account).toHaveAttribute('aria-expanded', 'false');
  await expect(account).toBeFocused();
});

test('notice detail keeps the legacy two-column layout and safely renders markdown', async ({
  page,
}) => {
  await mockAnonymousSession(page);
  const date = '2026-12-17T10:00:00Z';
  const author = { id: 1, username: 'author', nickname: '公告作者' };
  const notices = [
    { id: 42, title: '安全公告', author, created_at: date },
    { id: 43, title: '历史公告样例', author: null, created_at: date },
  ];
  await page.route('**/api/notices?*', (route) =>
    route.fulfill({
      json: { code: 'OK', message: 'success', trace_id: 'e2e', data: { items: notices } },
    }),
  );
  await page.route('**/api/notices/43', (route) =>
    route.fulfill({
      json: {
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: { ...notices[1], content: '没有作者的正文' },
      },
    }),
  );
  await page.route('**/api/notices/42', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: {
          id: 42,
          author_id: 1,
          author,
          title: '安全公告',
          content:
            '# 更新说明\n\n正文内容\n\n![站内图片](/api/uploads/site/notice.png)\n\n[xss](javascript:alert(1))\n\n<img src=x onerror=alert(1)>',
          created_at: '2026-12-17T10:00:00Z',
          updated_at: '2026-12-17T10:00:00Z',
          is_pinned: false,
          is_visible: true,
          pin_priority: 0,
        },
      }),
    }),
  );
  await page.route('**/api/uploads/site/notice.png', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'image/png',
      body: Buffer.from(
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/XioAAAAASUVORK5CYII=',
        'base64',
      ),
    }),
  );
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/');
  await expect(page.getByRole('img', { name: '济南大学在线测评系统' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'go-judge' })).toBeVisible();
  await page.getByRole('link', { name: '安全公告' }).press('Enter');
  await expect(page).toHaveURL('/notices/42');
  await expect(page.getByRole('heading', { name: '安全公告', level: 1 })).toBeVisible();
  const preview = page.locator('.md-editor-preview');
  await expect(preview.getByRole('heading', { name: '更新说明' })).toBeVisible();
  await expect(preview.locator('img')).toHaveAttribute('src', '/api/uploads/site/notice.png');
  await expect(preview.locator('a[href^="javascript:"], script, img[onerror]')).toHaveCount(0);
  const history = page.getByRole('heading', { name: '历史公告', exact: true }).locator('..');
  const main = page
    .getByRole('heading', { name: '安全公告', exact: true, level: 1 })
    .locator('../..');
  await expect(main.getByText('公告作者')).toBeVisible();
  await expect(history.getByRole('link', { name: /安全公告/ })).toHaveAttribute(
    'aria-current',
    'page',
  );
  expect((await history.boundingBox())?.y).toBe((await main.boundingBox())?.y);
  await page.setViewportSize({ width: 390, height: 844 });
  expect((await history.boundingBox())?.y).toBeGreaterThan(
    (await main.boundingBox())?.y ?? Infinity,
  );
  const other = history.getByRole('link', { name: /历史公告样例/ });
  await other.press('Enter');
  await expect(page).toHaveURL('/notices/43');
  await expect(other).toHaveAttribute('aria-current', 'page');
  await expect(other).not.toContainText('·');
});

test('public profile renders only the public view fields', async ({ page }) => {
  await mockAnonymousSession(page);
  await page.route('**/api/users/7', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: {
          id: 7,
          username: 'alice',
          nickname: 'Alice',
          avatar_url: null,
          profile: {
            school: 'Example University',
            major: 'CS',
            real_name: 'Alice',
            signature: 'Hello',
          },
          roles: [{ code: 'user', name: '用户' }],
          stats: { submission_count: 12, solved_count: 5, ac_count: 5, rank: 3 },
          created_at: '2026-01-01T00:00:00Z',
          email: 'private@example.test',
          student_no: 'private-student-number',
        },
      }),
    }),
  );
  await page.goto('/users/7');

  await expect(page.getByRole('heading', { name: 'Alice' })).toBeVisible();
  const information = page.getByRole('region', { name: '基本信息' });
  await expect(information.getByText('Example University')).toBeVisible();
  await expect(information.getByText('电子邮箱')).toHaveCount(0);
  await expect(page.getByText('安全设置')).toHaveCount(0);
  await expect(page.getByRole('button', { name: '编辑资料' })).toHaveCount(0);
  await expect(page.getByText('private@example.test')).toHaveCount(0);
  await expect(page.getByText('private-student-number')).toHaveCount(0);
  await expect(page.getByText('12')).toBeVisible();
  await expect(page.getByText('41.7%')).toBeVisible();
  await page.getByRole('button', { name: '返回排行榜' }).press('Enter');
  await expect(page).toHaveURL('/ranking');
});

test('profile edits send only changed public profile fields and upload a valid avatar', async ({
  page,
}) => {
  await mockOpenFeaturePolicy(page);
  let currentUser = {
    id: 7,
    username: 'alice',
    nickname: 'Alice',
    email: 'alice@example.test',
    student_no: 'private-student-number',
    avatar_url: null,
    profile: { school: 'Example University', major: 'CS', real_name: 'Alice', signature: 'Old' },
    password_initialized: true,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    roles: [{ code: 'user', name: '用户' }],
    perms: [],
    stats: { submission_count: 12, solved_count: 5, ac_count: 5, rank: 3 },
  };
  let profileUpdate: Record<string, unknown> | undefined;
  let avatarUploadContentType = '';
  await page.route('**/api/users/me', async (route) => {
    if (route.request().method() === 'PUT') {
      profileUpdate = route.request().postDataJSON() as Record<string, unknown>;
      const profile = profileUpdate.profile as Record<string, string> | undefined;
      currentUser = {
        ...currentUser,
        profile: { ...currentUser.profile, ...profile },
      };
      return route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ code: 'OK', message: 'success', trace_id: 'e2e' }),
      });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: currentUser,
      }),
    });
  });
  await page.route('**/api/users/me/avatar', async (route) => {
    avatarUploadContentType = route.request().headers()['content-type'] ?? '';
    currentUser = { ...currentUser, avatar_url: '/api/uploads/avatar/abc123.png' };
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: { filename: 'abc123.png', size_bytes: 68, url: currentUser.avatar_url },
      }),
    });
  });
  await page.route('**/api/uploads/avatar/abc123.png', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'image/png',
      body: Buffer.from(
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/XioAAAAASUVORK5CYII=',
        'base64',
      ),
    }),
  );
  await page.goto('/settings/profile');

  await page.getByRole('button', { name: '编辑资料' }).click();
  await expect(page.getByLabel('昵称')).toBeDisabled();
  await page.getByLabel('个人简介').fill('Updated');
  await page.getByRole('button', { name: '保存更改' }).click();
  await expect(page.getByRole('status')).toContainText('资料已保存');
  expect(profileUpdate).toEqual({ profile: { signature: 'Updated' } });

  const fileInput = page.locator('input[type="file"]');
  await fileInput.setInputFiles({
    name: 'not-image.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('x'),
  });
  await expect(page.getByRole('alert')).toContainText('仅支持 JPEG、PNG、GIF 或 WebP');

  await fileInput.setInputFiles({
    name: 'avatar.png',
    mimeType: 'image/png',
    buffer: Buffer.from('png'),
  });
  await page.getByRole('button', { name: '上传头像' }).click();
  await expect(page.getByRole('status')).toContainText('头像已更新');
  expect(avatarUploadContentType).toMatch(/^multipart\/form-data; boundary=/i);
  await expect(page.locator('img[alt="头像预览"]')).toHaveAttribute(
    'src',
    '/api/uploads/avatar/abc123.png',
  );
  await page.getByRole('menuitem', { name: '安全设置' }).press('Enter');
  await expect(page).toHaveURL('/change-password');
});

test('nickname editing is permission-gated and surfaces a server rejection', async ({ page }) => {
  await mockOpenFeaturePolicy(page);
  await page.route('**/api/users/me', (route) => {
    if (route.request().method() === 'PUT')
      return route.fulfill({
        status: 403,
        contentType: 'application/json',
        body: JSON.stringify({
          code: 'PERM_FORBIDDEN',
          message: 'private detail',
          trace_id: 'e2e',
        }),
      });
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: {
          id: 7,
          username: 'alice',
          nickname: 'Alice',
          email: 'alice@example.test',
          profile: {},
          password_initialized: true,
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
          roles: [{ code: 'user', name: '用户' }],
          perms: ['user:update:nickname'],
          stats: { submission_count: 0, solved_count: 0, ac_count: 0 },
        },
      }),
    });
  });
  await page.goto('/settings/profile');
  await page.getByRole('button', { name: '编辑资料' }).click();
  const nickname = page.getByLabel('昵称');
  await expect(nickname).toBeEnabled();
  await nickname.fill('Alice Updated');
  await page.getByRole('button', { name: '保存更改' }).click();
  await expect(page.getByRole('alert')).toContainText('当前账号暂不能执行此操作');
  await expect(nickname).toHaveValue('Alice Updated');
  await expect(page.getByText('private detail')).toHaveCount(0);
});

test('ranking preserves API order and paginates using query parameters', async ({ page }) => {
  await mockAnonymousSession(page);
  await page.route('**/api/users/rank**', (route) => {
    const url = new URL(route.request().url());
    const pageNumber = Number(url.searchParams.get('page'));
    const rows =
      pageNumber === 1
        ? [
            {
              id: 2,
              rank: 1,
              username: 'first',
              nickname: 'First',
              avatar_url: null,
              roles: [],
              solved_count: 8,
              submission_count: 10,
              ac_count: 8,
              last_solved_at: null,
            },
            {
              id: 1,
              rank: 2,
              username: 'second',
              nickname: 'Second',
              avatar_url: null,
              roles: [],
              solved_count: 7,
              submission_count: 12,
              ac_count: 7,
              last_solved_at: null,
            },
          ]
        : [
            {
              id: 3,
              rank: 21,
              username: 'third',
              nickname: 'Third',
              avatar_url: null,
              roles: [],
              solved_count: 1,
              submission_count: 2,
              ac_count: 1,
              last_solved_at: null,
            },
          ];
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: { items: rows, page: pageNumber, page_size: 20, total: 21 },
      }),
    });
  });
  await page.goto('/ranking');

  const rows = page.getByRole('table').locator('tbody tr');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('First');
  await expect(rows.nth(1)).toContainText('Second');
  await page.getByRole('button', { name: '下一页' }).press('Enter');
  await expect(page).toHaveURL('/ranking?page=2');
  await expect(rows).toHaveCount(1);
  await expect(rows.nth(0)).toContainText('Third');
});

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
  await page.getByRole('button', { name: '登录', exact: true }).click();
  await expect(page).toHaveURL('/');
  await expect(page.getByRole('heading', { name: '系统公告' })).toBeVisible();
  await page.getByRole('button', { name: '打开用户菜单' }).click();
  await expect(page.getByRole('link', { name: '账户安全' })).toBeVisible();
});

test('invalid login and closed registration show safe messages', async ({ page }) => {
  let registrationOpen = true;
  page.on('response', (response) => {
    if (
      response.status() === 403 &&
      response.request().method() === 'POST' &&
      new URL(response.url()).pathname === '/api/auth/register'
    ) {
      registrationOpen = false;
    }
  });
  await mockRegistrationPolicy(page, () => registrationOpen);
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
  await page.getByRole('button', { name: '登录', exact: true }).click();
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
  await mockRegistrationPolicy(page);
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
  await mockAnonymousSession(page);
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
  await page
    .getByRole('alert')
    .filter({ hasText: '无法确认登录状态' })
    .getByRole('button', { name: '重试' })
    .click();
  await page.getByRole('button', { name: '打开用户菜单' }).click();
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
  await page.getByRole('button', { name: '登录', exact: true }).click();
  await expect(page.getByRole('heading', { name: '系统公告' })).toBeVisible();
  await page.getByRole('button', { name: '打开用户菜单' }).click();
  await page.getByRole('link', { name: '账户安全' }).click();
  await expect(page.locator('form .p-inputgroup')).toHaveCount(2);
  await expect(page.getByLabel('当前密码')).toHaveCount(0);
  await page.locator('#new-password').fill('new-strong');
  await page.locator('#confirm-new-password').fill('new-strong');
  await page.locator('#confirm-new-password').press('Enter');
  await expect(page.getByRole('status')).toContainText('当前登录状态保持有效');
  await page.getByRole('link', { name: '返回首页' }).click();
  await expect(page.getByRole('heading', { name: '系统公告' })).toBeVisible();
  await page.getByRole('button', { name: '打开用户菜单' }).click();
  await expect(page.getByRole('link', { name: '账户安全' })).toBeVisible();

  await page.route('**/api/users/me/password', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ code: 'OK', message: 'success', trace_id: 'e2e' }),
    }),
  );
  await page.getByRole('link', { name: '账户安全' }).click();
  const security = page.locator('form > section.space-y-6');
  await expect(security.locator('label')).toHaveText(['当前密码', '新密码', '确认新密码']);
  await expect(security.getByRole('button', { name: '修改密码' })).toHaveClass(/p-button-warn/);
  await expect(security.getByLabel('当前密码')).toHaveCSS('width', '228.5px');
  await page.getByLabel('当前密码').fill('new-strong');
  await page.locator('#new-password').fill('another-strong');
  await page.locator('#confirm-new-password').fill('another-strong');
  await page.locator('#confirm-new-password').press('Enter');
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
  await page.getByRole('button', { name: '登录', exact: true }).click();
  await page.getByRole('button', { name: '打开用户菜单' }).click();
  await page.getByRole('button', { name: '登出', exact: true }).click();
  await page.getByRole('button', { name: '打开用户菜单' }).click();
  await expect(page.getByRole('link', { name: '登录' })).toBeVisible();
});

test('classic 403 and 404 use their original outlets and keyboard return actions', async ({
  page,
}) => {
  await mockAnonymousSession(page);
  await page.goto('/forbidden');
  await expect(page.getByRole('heading', { name: '访问被拒绝' })).toBeVisible();
  await expect(page.locator('.layout-topbar')).toBeVisible();
  await expect(page.locator('.forbidden-body .footer')).toHaveText('Rhenium');
  await page.getByRole('button', { name: '返回首页' }).press('Enter');
  await expect(page).toHaveURL('/');
  await expect(page.getByRole('heading', { name: '系统公告' })).toBeVisible();

  // The public app has no link to the forbidden state. Enter using the existing router.
  await page.locator('#app').evaluate(async (root) => {
    const appRoot = root as HTMLElement & {
      __vue_app__: { config: { globalProperties: { $router: Router } } };
    };
    await appRoot.__vue_app__.config.globalProperties.$router.push('/forbidden');
  });
  await page.getByRole('button', { name: '返回上一页' }).press('Space');
  await expect(page).toHaveURL('/');

  await page.goto('/not-a-rhenium-route');
  await expect(page.getByRole('heading', { name: '页面找不到了' })).toBeVisible();
  await expect(page.locator('.layout-topbar')).toHaveCount(0);
  await expect(page.locator('.not-found-body .footer')).toHaveText('Rhenium · 找不到目标');
  await page.getByRole('link', { name: '返回网站首页' }).press('Enter');
  await expect(page).toHaveURL('/');
  await expect(page.locator('.layout-topbar')).toBeVisible();
});

test('a delayed route shows global progress and a failed view import can return home', async ({
  page,
}) => {
  await mockAnonymousSession(page);
  let failImport = () => {};
  const importPending = new Promise<void>((resolve) => {
    failImport = resolve;
  });
  await page.route('**/src/themes/classic/pages/problems/ProblemPage.vue*', async (route) => {
    await importPending;
    await route.abort('failed');
  });
  const request = page.waitForRequest((entry) => entry.url().includes('/problems/ProblemPage.vue'));
  await page.goto('/problems/2601', { waitUntil: 'domcontentloaded' });
  await request;
  try {
    await expect(page.locator('#nprogress .bar')).toBeVisible();
  } finally {
    failImport();
  }
  await expect(page.getByRole('alert')).toContainText('页面暂时无法显示');
  await expect(page.locator('#nprogress')).toHaveCount(0);
  await page.getByRole('button', { name: '返回首页' }).press('Enter');
  await expect(page).toHaveURL('/');
  await expect(page.getByRole('heading', { name: '系统公告' })).toBeVisible();
});

test('V04 problem catalog keeps the legacy two-column order and contract fields', async ({
  page,
}) => {
  await page.route('**/api/users/me', (route) =>
    route.fulfill({
      json: {
        ...loginSummary,
        data: { ...loginSummary.data, password_initialized: true, roles: [] },
      },
    }),
  );
  await page.route('**/api/tags**', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: [{ id: 7, name: '图论', color: '#2563eb', description: null }],
      }),
    }),
  );
  let listFailed = true;
  await page.route('**/api/problems?**', (route) => {
    if (listFailed) {
      listFailed = false;
      return route.abort();
    }
    const query = new URL(route.request().url()).searchParams;
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: {
          items:
            query.get('keyword') === '不存在'
              ? []
              : [
                  {
                    id: 1001,
                    display_id: 'A1001',
                    title: '最短路',
                    visibility: 1,
                    judge_mode: 'default',
                    time_limit_ms: 1000,
                    memory_limit_mb: 128,
                    judge_version: 1,
                    submission_count: 10,
                    ac_count: 6,
                    wa_count: 2,
                    tle_count: 1,
                    mle_count: 0,
                    re_count: 1,
                    is_solved: true,
                    tags: [{ id: 7, name: '图论', color: '#2563eb', description: null }],
                  },
                ],
          page: Number(query.get('page')),
          page_size: Number(query.get('page_size')),
          total: query.get('keyword') === '不存在' ? 0 : 61,
        },
      }),
    });
  });
  await page.goto('/problems');
  await expect(page.getByRole('alert')).toHaveText(/题目列表暂时无法加载/);
  await page.getByRole('button', { name: '重试' }).click();

  await expect(page.getByRole('heading', { name: '题目列表' })).toBeVisible();
  await expect(page.getByRole('link', { name: '最短路' })).toBeVisible();
  const sidebar = page.getByLabel('题目统计和标签');
  await expect(sidebar).toBeVisible();
  const table = page.getByRole('table');
  await expect(table.getByRole('columnheader')).toHaveText([
    '状态',
    '题目ID',
    '题目名称',
    '题目标签',
    '总提交',
    '通过次数',
    '通过率',
  ]);
  await expect(table.getByText('60%', { exact: true })).toBeVisible();
  await expect(table.getByRole('row').nth(1).getByRole('cell').first()).toHaveText('AC');
  await expect(sidebar.getByRole('heading', { name: '最短路' })).toHaveCount(0);
  await page.getByRole('link', { name: '最短路' }).focus();
  await expect(sidebar.getByRole('heading', { name: '最短路' })).toBeVisible();
  for (const [verdict, percentage] of [
    ['AC', '60'],
    ['WA', '20'],
    ['TLE', '10'],
    ['MLE', '0'],
    ['RE', '10'],
  ] as const) {
    const bar = sidebar.getByRole('progressbar', { name: `${verdict} 占比` });
    await expect(bar).toHaveAttribute('aria-valuenow', percentage);
    await expect(bar).toHaveText('');
  }
  await expect(sidebar.getByRole('img', { name: 'CE 占比暂无数据' })).toBeVisible();
  await page.getByRole('link', { name: '最短路' }).hover();
  const nextPage = page.getByRole('button', { name: 'Next Page' });
  await nextPage.press('Enter');
  await expect(page).toHaveURL(/page=2/);
  await expect(table.getByRole('link', { name: '最短路' })).toBeVisible();
  await expect(nextPage).toBeFocused();
  const tag = sidebar.getByRole('button', { name: '图论' });
  await tag.press('Space');
  await expect(page).toHaveURL(/tag_id=7$/);
  await expect(tag).toHaveAttribute('aria-pressed', 'true');
  await page.goto('/problems');
  await expect(page).toHaveURL('/problems');
  const search = page.getByRole('textbox', { name: '题目名' });
  await search.fill('不存在');
  await search.press('Enter');
  await expect(page.getByRole('heading', { name: '暂无题目' })).toBeVisible();
  await search.fill('');
  await page.getByRole('button', { name: '搜索题目' }).click();
  await expect(page).toHaveURL('/problems');
  await expect(table.getByRole('link', { name: '最短路' })).toBeVisible();
  const refresh = page.waitForResponse((response) => {
    const url = new URL(response.url());
    return url.pathname === '/api/problems' && url.searchParams.get('page') === '1';
  });
  await page.getByRole('button', { name: '刷新题目' }).click();
  expect((await refresh).ok()).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(1280);
  await page.getByRole('button', { name: '随机一题' }).click();
  await expect(page).toHaveURL('/problems/1001');
});

test('V04 problem detail preserves field order and sanitizes statement content', async ({
  page,
  context,
}) => {
  await mockAnonymousSession(page);
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.route('**/api/problems/1001', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        code: 'OK',
        message: 'success',
        trace_id: 'e2e',
        data: {
          id: 1001,
          display_id: 'A1001',
          title: '最短路',
          description:
            '# 题目描述\n\n安全正文 <script>alert(1)</script>\n\n![图](/api/uploads/problem/a.png)',
          input_desc: '输入描述',
          output_desc: '输出描述',
          examples: [{ input: '1 2', output: '3' }],
          hint: '$x < y$',
          visibility: 1,
          judge_mode: 'default',
          judge_case_mode: 'fail_fast',
          time_limit_ms: 1000,
          memory_limit_mb: 128,
          stack_limit_mb: 0,
          remove_end_blank: false,
          code_share: false,
          open_case_result: false,
          judge_version: 1,
          submission_count: 10,
          ac_count: 6,
          languages: [],
          tags: [{ id: 7, name: '图论', color: '#2563eb', description: null }],
        },
      }),
    }),
  );
  await page.route('**/api/uploads/problem/a.png', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'image/png',
      body: Buffer.from(
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/XioAAAAASUVORK5CYII=',
        'base64',
      ),
    }),
  );
  await page.goto('/problems/1001');

  await expect(page.getByRole('heading', { name: '最短路' })).toBeVisible();
  await expect(page.locator('h2').filter({ hasText: '题目描述' })).toBeVisible();
  await expect(page.locator('h2').filter({ hasText: '输入格式' })).toBeVisible();
  await expect(page.locator('h2').filter({ hasText: '输出格式' })).toBeVisible();
  await expect(page.locator('h2').filter({ hasText: '输入输出样例' })).toBeVisible();
  await expect(page.locator('h2').filter({ hasText: '提示' })).toBeVisible();
  await expect(page.locator('#problem-preview-description script')).toHaveCount(0);
  await expect(page.locator('#problem-preview-description img')).toHaveAttribute(
    'src',
    '/api/uploads/problem/a.png',
  );
  await expect(page.locator('#problem-preview-hint .katex')).toBeVisible();
  await expect(page.locator('.p-tag')).toHaveText([
    '题目ID: A1001',
    '时间限制: 1 S',
    '空间限制: 128MiB',
    '类型: ACM',
    '判题模式: 传统',
    '测试点模式: 遇错停判(顺序测评)',
  ]);
  await page.getByRole('button', { name: '复制输入样例' }).press('Enter');
  await expect(page.getByRole('status').getByText('已复制样例。')).toBeVisible();
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('1 2');
});

test('V04 problem detail distinguishes forbidden, missing, and retryable results', async ({
  page,
}) => {
  await mockAnonymousSession(page);
  let requests = 0;
  await page.route('**/api/problems/42', (route) => {
    requests += 1;
    return requests === 1
      ? route.abort()
      : route.fulfill({ status: 403, json: { code: 'PROBLEM_HIDDEN', message: 'Forbidden' } });
  });

  await page.goto('/problems/42');
  await expect(page.getByRole('heading', { name: '题目暂时无法加载' })).toBeVisible();
  await page.getByRole('button', { name: '重试' }).press('Enter');
  await expect(page.getByRole('heading', { name: '访问受限' })).toBeVisible();
  await expect(page.getByText('您没有权限查看此题目, 可能是题目未开放')).toBeVisible();
  await expect(page.getByRole('link', { name: '返回题库' })).toHaveAttribute('href', '/problems');
  const warning = page
    .locator('.p-toast-message-warn')
    .getByText('您没有权限查看此题目', { exact: true });
  await expect(warning).toBeVisible();
  await expect(warning).toBeHidden({ timeout: 5000 });
  await expect(page.getByRole('heading', { name: '访问受限' })).toBeVisible();
  await page.goto('/problems/invalid');
  await expect(page.getByRole('heading', { name: '题目不存在' })).toBeVisible();
});
