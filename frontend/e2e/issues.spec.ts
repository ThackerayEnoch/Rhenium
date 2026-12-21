import { expect, test, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

type Detail = components['schemas']['IssueDetailDto'];
const created = '2026-12-18T08:00:00Z';
const user = {
  id: 7,
  nickname: 'Alice',
  username: 'alice',
  roles: [],
  perms: [],
  password_initialized: true,
};
const tag = { id: 1, name: '功能请求', color: null };
const comment = {
  id: 81,
  issue_id: 41,
  user_id: 8,
  content: '已复现 **问题**。',
  created_at: created,
  updated_at: created,
};
const issue: Detail = {
  id: 41,
  title: '反馈标题',
  description: '反馈 **正文**',
  user_id: 7,
  is_visible: true,
  status: 0,
  priority: 0,
  created_at: created,
  updated_at: created,
  author: { id: 7, nickname: 'Alice' },
  tags: [tag],
  comment_count: 1,
  comments: [comment],
};

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, data, trace_id: 'e2e' } });
}

async function setup(
  page: Page,
  actor: (Partial<typeof user> & { perms?: string[] }) | null = user,
  initial: Partial<Detail> = {},
) {
  let current = actor;
  let detail: Detail = { ...issue, ...initial };
  await page.route('**/api/users/me', (route) =>
    current ? reply(route, { ...user, ...current }) : reply(route, null, 401, 'AUTH_UNAUTHORIZED'),
  );
  await page.route('**/api/auth/login', (route) => {
    current = user;
    return reply(route, user);
  });
  await page.route('**/api/tags**', (route) => reply(route, [tag]));
  await page.route('**/api/system/feature-policy', (route) =>
    reply(route, {
      allow_avatar_upload: true,
      allow_profile_update: true,
      allow_submission: true,
      allow_issue_feedback: true,
    }),
  );
  await page.route('**/api/users/8', (route) => reply(route, { id: 8, nickname: 'Bob' }));
  await page.route('**/api/issues?**', (route) => {
    const query = new URL(route.request().url()).searchParams;
    const page = Number(query.get('page'));
    return reply(route, {
      items: [{ ...detail, status: Number(query.get('status') ?? 0) }],
      total: 21,
      page,
      page_size: 10,
    });
  });
  await page.route('**/api/issues/*', (route) => {
    if (
      route.request().url().endsWith('/42') ||
      (!detail.is_visible &&
        current?.id !== detail.user_id &&
        !current?.perms?.includes('issue:view:all'))
    ) {
      return reply(route, null, 404, 'ISSUE_NOT_FOUND');
    }
    if (route.request().method() === 'PUT') {
      const body = route.request().postDataJSON();
      detail = { ...detail, ...body };
    }
    return reply(route, detail);
  });
  await page.route('**/api/issues/41/comments', (route) => {
    const body = route.request().postDataJSON();
    const newComment = { ...comment, id: 82, content: body.content };
    detail = { ...detail, comments: [...detail.comments, newComment], comment_count: 2 };
    return reply(route, newComment, 201);
  });
}

test('feedback menu opens by keyboard and the list sends single filters, pages and login return', async ({
  page,
}) => {
  await setup(page, null);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/issues');
  const nav = page.getByRole('menubar', { name: '主导航' });
  await expect(nav).toBeHidden();
  await page.locator('.p-megamenu-button').press('Enter');
  await expect(nav.getByRole('link', { name: '反馈' })).toHaveAttribute('aria-current', 'page');
  await nav.focus();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await expect(nav).toBeHidden();
  await expect(page.getByText('共 21 条反馈，当前显示 1-1')).toBeVisible();
  await page.locator('.p-paginator-next').press('Enter');
  await expect(page.getByText('共 21 条反馈，当前显示 11-11')).toBeVisible();
  const request = page.waitForRequest((req) => {
    const url = new URL(req.url());
    return (
      url.pathname === '/api/issues' &&
      url.searchParams.get('status') === '4' &&
      url.searchParams.get('page') === '1'
    );
  });
  await page.getByRole('button', { name: '已关闭' }).click();
  await request;
  await page.getByRole('button', { name: '查看全部' }).click();
  await expect(page).toHaveURL(/\/login\?redirect=/);
  await page.getByPlaceholder('用户名(学号)').fill('alice');
  await page.getByPlaceholder('密码').fill('example');
  await page.getByRole('button', { name: '登录', exact: true }).click();
  await expect(page).toHaveURL('/issues?mine=true');
  await expect(page.getByRole('button', { name: '只看我的' })).toBeVisible();
});

test('creation previews staged images, reuses partial upload successes, and returns to the list', async ({
  page,
}) => {
  await setup(page);
  const uploads: string[] = [];
  let saved: unknown;
  await page.route('**/api/uploads/issue', (route) => {
    const body = route.request().postData() ?? '';
    const filename = body.match(/filename="([^"]+)"/)?.[1] ?? '';
    expect(body).toContain('name="file"');
    uploads.push(filename);
    if (uploads.length === 2) return reply(route, null, 413, 'VALIDATION_FAILED');
    return reply(route, { url: `/api/uploads/issue/${filename}` }, 201);
  });
  await page.route('**/api/issues', (route) => {
    saved = route.request().postDataJSON();
    return reply(route, issue, 201);
  });
  await page.goto('/issues/new');
  await page.getByLabel('标题', { exact: true }).fill('新反馈');
  const editor = page.locator('#issue-create-editor');
  await editor.getByRole('textbox').fill('截图：');
  const png = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/l9kAAAAASUVORK5CYII=',
    'base64',
  );
  await editor.getByTitle('图片', { exact: true }).hover();
  const chooser = page.waitForEvent('filechooser');
  await editor.getByRole('menuitem', { name: '上传图片', exact: true }).click();
  await (
    await chooser
  ).setFiles([
    { name: 'first.png', mimeType: 'image/png', buffer: png },
    { name: 'second.png', mimeType: 'image/png', buffer: png },
  ]);
  await expect(editor.getByRole('textbox')).toContainText('blob:');
  await page.getByRole('button', { name: '预览', exact: true }).click();
  await expect(page.locator('#issue-create-preview img[src^="blob:"]')).toHaveCount(2);
  await page.getByRole('button', { name: '提交反馈' }).click();
  await expect(page.getByRole('alert')).toContainText('图片超过上传大小限制');
  expect(saved).toBeUndefined();
  await page.getByRole('button', { name: '提交反馈' }).click();
  await expect(page).toHaveURL('/issues');
  expect(uploads).toEqual(['first.png', 'second.png', 'second.png']);
  expect(saved).toMatchObject({ title: '新反馈', priority: 0, tag_ids: [] });
  expect(JSON.stringify(saved)).toContain('/api/uploads/issue/first.png');
  expect(JSON.stringify(saved)).not.toContain('blob:');
});

test('server feature closure keeps issue draft and retries manually after reopening', async ({
  page,
}) => {
  await setup(page);
  let allowIssueFeedback = true;
  let uploadCount = 0;
  let saveCount = 0;
  await page.unroute('**/api/system/feature-policy');
  await page.route('**/api/system/feature-policy', (route) =>
    reply(route, {
      allow_avatar_upload: true,
      allow_profile_update: true,
      allow_submission: true,
      allow_issue_feedback: allowIssueFeedback,
    }),
  );
  await page.route('**/api/uploads/issue', (route) => {
    uploadCount += 1;
    if (!allowIssueFeedback)
      return reply(route, { feature: 'issue_feedback' }, 403, 'FEATURE_DISABLED');
    const filename =
      route
        .request()
        .postData()
        ?.match(/filename="([^"]+)"/)?.[1] ?? 'draft.png';
    return reply(route, { url: `/api/uploads/issue/${filename}` }, 201);
  });
  await page.route('**/api/issues', (route) => {
    if (route.request().method() !== 'POST') return route.continue();
    saveCount += 1;
    if (!allowIssueFeedback)
      return reply(route, { feature: 'issue_feedback' }, 403, 'FEATURE_DISABLED');
    return reply(route, issue, 201);
  });
  await page.goto('/issues/new');
  await page.getByLabel('标题', { exact: true }).fill('动态关闭反馈');
  const editor = page.locator('#issue-create-editor');
  await editor.getByRole('textbox').fill('草稿图片：');
  const png = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/l9kAAAAASUVORK5CYII=',
    'base64',
  );
  await editor.getByTitle('图片', { exact: true }).hover();
  const chooser = page.waitForEvent('filechooser');
  await editor.getByRole('menuitem', { name: '上传图片', exact: true }).click();
  await (await chooser).setFiles({ name: 'dynamic.png', mimeType: 'image/png', buffer: png });
  await expect(editor.getByRole('textbox')).toContainText('blob:');
  allowIssueFeedback = false;
  await page.getByRole('button', { name: '提交反馈' }).click();
  await expect(page.locator('#issue-create').getByRole('alert')).toContainText('当前暂不允许');
  expect(uploadCount).toBe(1);
  expect(saveCount).toBe(0);
  await expect(editor.getByRole('textbox')).toContainText('blob:');
  allowIssueFeedback = true;
  const retry = page.getByRole('button', { name: '重新读取设置' }).last();
  await expect(retry).toBeVisible({ timeout: 3000 });
  await retry.click();
  await expect(retry).toBeHidden();
  await page.waitForTimeout(300);
  await page.getByRole('button', { name: '提交反馈' }).click();
  expect(uploadCount).toBe(2);
  await page.getByRole('button', { name: '提交反馈' }).click();
  expect(saveCount).toBeGreaterThanOrEqual(1);
  await expect(page).toHaveURL('/issues');
});

test('guest comments return through login and hidden versus missing issues look the same', async ({
  page,
}) => {
  await setup(page, null);
  await page.goto('/issues/41');
  await expect(page.getByRole('heading', { name: /反馈标题/ })).toBeVisible();
  await expect(page.getByText('Bob', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '登录后评论' }).click();
  await expect(page).toHaveURL(/\/login\?redirect=\/issues\/41/);
  await page.goto('/issues/42');
  await expect(page.getByText('反馈不存在')).toBeVisible();
  await setup(page, null, { is_visible: false });
  await page.goto('/issues/41');
  await expect(page.getByText('反馈不存在')).toBeVisible();
  await expect(page.getByText('反馈标题')).toHaveCount(0);
});

test('detail actions sit below the title on mobile and beside it at the grid breakpoint', async ({
  page,
}) => {
  await setup(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/issues/41');
  const heading = page.getByRole('heading', { name: /反馈标题/ });
  const metadata = page.getByText(/创建于/);
  const hide = page.getByRole('button', { name: '设置为隐藏' });
  const edit = page.getByRole('button', { name: '编辑', exact: true });
  const close = page.getByRole('button', { name: '关闭反馈' });
  const description = page.locator('#issue-detail-content');
  await expect(hide).toBeVisible();

  for (const width of [390, 767, 768, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const [titleBox, metadataBox, actionBox, closeBox, descriptionBox] = await Promise.all(
      [heading, metadata, hide, close, description].map((element) => element.boundingBox()),
    );
    if (!titleBox || !metadataBox || !actionBox || !closeBox || !descriptionBox) {
      throw new Error('Missing issue header or description geometry');
    }
    if (width < 768) {
      expect(actionBox.y).toBeGreaterThanOrEqual(metadataBox.y + metadataBox.height);
      expect(actionBox.x).toBeCloseTo(titleBox.x);
      expect(closeBox.x + closeBox.width).toBeLessThanOrEqual(width);
      expect(closeBox.y + closeBox.height).toBeLessThan(descriptionBox.y);
    } else {
      expect(actionBox.x).toBeGreaterThanOrEqual(titleBox.x + titleBox.width);
      expect(actionBox.y).toBeLessThan(metadataBox.y + metadataBox.height);
    }
  }

  await page.setViewportSize({ width: 390, height: 844 });
  await hide.focus();
  await page.keyboard.press('Tab');
  await expect(edit).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog', { name: '编辑反馈' })).toBeVisible();
});

test('owner edits an open issue and closes it without moderation actions', async ({ page }) => {
  await setup(page);
  await page.goto('/issues/41');
  await page.getByRole('button', { name: '编辑', exact: true }).click();
  const editor = page.getByRole('dialog', { name: '编辑反馈' });
  await editor.getByLabel('标题', { exact: true }).fill('反馈已编辑');
  const update = page.waitForRequest((req) => req.method() === 'PUT');
  await editor.getByRole('button', { name: '保存修改' }).click();
  expect((await update).postDataJSON()).not.toHaveProperty('priority');
  await expect(page.getByRole('heading', { name: /反馈已编辑/ })).toBeVisible();
  await page.getByRole('button', { name: '关闭反馈' }).click();
  await expect(page.getByText('该问题已关闭，无法添加评论。')).toBeVisible();
  await expect(page.getByRole('button', { name: '提交评论' })).toBeDisabled();
  await expect(page.getByRole('button', { name: '重新打开' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: '删除反馈' })).toHaveCount(0);
});

test('moderator comments while closed, reopens and confirms each deletion', async ({ page }) => {
  await setup(
    page,
    { ...user, id: 8, perms: ['issue:manage', 'issue:view:all'] },
    { status: 4, is_visible: false },
  );
  await page.route('**/api/admin/issues/41**', (route) => reply(route, null));
  await page.goto('/issues/41');
  await page.locator('#issue-comment-editor').getByRole('textbox').fill('管理员回复');
  await page.getByRole('button', { name: '提交评论' }).click();
  await expect(page.getByText('管理员回复', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '重新打开' }).click();
  await expect(page.locator('.p-tag').getByText('已提交', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '删除评论 81' }).click();
  const confirm = page.getByRole('dialog', { name: '确认删除' });
  await confirm.getByRole('button', { name: '取消' }).press('Enter');
  await expect(page.getByText('已复现', { exact: false })).toBeVisible();
  await page.getByRole('button', { name: '删除评论 81' }).click();
  await confirm.getByRole('button', { name: '删除', exact: true }).click();
  await expect(page.getByRole('button', { name: '删除评论 81' })).toHaveCount(0);
  await page.getByRole('button', { name: '删除反馈' }).click();
  await confirm.getByRole('button', { name: '删除', exact: true }).click();
  await expect(page).toHaveURL('/issues');
});
