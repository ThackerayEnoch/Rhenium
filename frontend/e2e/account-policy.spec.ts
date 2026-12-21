import { expect, test, type Page, type Route } from '@playwright/test';

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, message: 'fixture', trace_id: 'b4-c1', data } });
}
async function visible(page: Page) {
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
}

test('registration refreshes policy and requires student number without replaying a rejected write', async ({
  page,
}) => {
  let allowed = true;
  let required = true;
  let fail = false;
  let submissions = 0;
  let sent: unknown;
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      switch (new URL(route.request().url()).pathname) {
        case '/api/users/me':
          return reply(route, null, 401, 'AUTH_UNAUTHORIZED');
        case '/api/auth/registration-policy':
          return fail
            ? reply(route, null, 503, 'SERVICE_UNAVAILABLE')
            : reply(route, { allow_register: allowed, require_student_no: required });
        case '/api/auth/register':
          submissions++;
          sent = route.request().postDataJSON();
          return allowed ? reply(route, { id: 8 }, 201) : reply(route, null, 403, 'PERM_FORBIDDEN');
        default:
          return reply(route, null, 404, 'NOT_FOUND');
      }
    },
  );
  await page.goto('/register');
  const student = page.getByLabel('学号', { exact: true });
  await expect(student).toHaveAttribute('required', '');
  await expect(page.getByText('学号为必填项。')).toBeVisible();
  const submit = page.getByRole('button', { name: '注册', exact: true });
  await page.getByLabel('用户名').fill('fixture-user');
  await page.getByLabel('邮箱').fill('fixture@example.test');
  await page.locator('#register-password').fill('Fixture-Password-99!');
  await page.locator('#register-confirm-password').fill('Fixture-Password-99!');
  await submit.click();
  expect(submissions).toBe(0);

  allowed = false;
  await student.fill('  C1-2026  ');
  await submit.click();
  await expect(page.getByText('当前暂不开放注册。').first()).toBeVisible();
  await expect(submit).toBeDisabled();
  await expect(page.getByLabel('用户名')).toHaveValue('fixture-user');
  await expect(student).toHaveValue('  C1-2026  ');
  await expect(page.locator('#register-password')).toHaveValue('');
  await expect(page.getByRole('link', { name: '返回登录' })).toBeVisible();
  expect(submissions).toBe(1);

  fail = true;
  await visible(page);
  await expect(page.getByText('暂时无法读取注册设置。')).toBeVisible();
  await expect(submit).toBeDisabled();
  allowed = true;
  required = false;
  fail = false;
  const retry = page.getByRole('button', { name: '重试读取设置' });
  await expect(retry).toHaveAccessibleDescription('暂时无法读取注册设置。');
  await retry.press('Enter');
  await expect(student).not.toHaveAttribute('required', '');
  await expect(submit).toBeEnabled();
  expect(submissions).toBe(1);
  await page.locator('#register-password').fill('Fixture-Password-99!');
  await page.locator('#register-confirm-password').fill('Fixture-Password-99!');
  await submit.click();
  await expect(page.getByText('注册成功。请使用新账户登录。')).toBeVisible();
  expect(sent).toMatchObject({
    username: 'fixture-user',
    email: 'fixture@example.test',
    student_no: 'C1-2026',
  });
  expect(submissions).toBe(2);
  await expect(page).toHaveURL('/register');
});

test('profile and avatar close independently and denied drafts can be saved after reopening', async ({
  page,
}) => {
  let profile = true;
  let avatar = true;
  let fail = false;
  let profileWrites = 0;
  let avatarWrites = 0;
  let nickname = '原有昵称';
  let avatarUrl = '/api/uploads/avatar/old.png';
  const account = {
    id: 8,
    username: 'fixture',
    email: 'fixture@example.test',
    roles: [],
    profile: {},
    perms: ['user:update:nickname'],
    password_initialized: true,
    stats: { submission_count: 0, solved_count: 0, ac_count: 0 },
  };
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      switch (new URL(route.request().url()).pathname) {
        case '/api/users/me':
          if (route.request().method() === 'PUT') {
            profileWrites++;
            if (!profile)
              return reply(route, { feature: 'profile_update' }, 403, 'FEATURE_DISABLED');
            nickname = (route.request().postDataJSON() as { nickname: string }).nickname;
            return reply(route, null);
          }
          return reply(route, { ...account, nickname, avatar_url: avatarUrl });
        case '/api/system/feature-policy':
          return fail
            ? reply(route, null, 503, 'SERVICE_UNAVAILABLE')
            : reply(route, {
                allow_avatar_upload: avatar,
                allow_profile_update: profile,
                allow_submission: true,
                allow_issue_feedback: true,
              });
        case '/api/users/me/avatar':
          avatarWrites++;
          if (!avatar) return reply(route, { feature: 'avatar_upload' }, 403, 'FEATURE_DISABLED');
          avatarUrl = '/api/uploads/avatar/new.png';
          return reply(route, {
            url: avatarUrl,
            filename: 'new.png',
            content_type: 'image/png',
            size_bytes: 9,
          });
        case '/api/uploads/avatar/old.png':
        case '/api/uploads/avatar/new.png':
          return route.fulfill({ status: 200, contentType: 'image/png', body: '' });
        default:
          return reply(route, null, 404, 'NOT_FOUND');
      }
    },
  );
  await page.goto('/settings/profile');
  await page.getByRole('button', { name: '编辑资料' }).click();
  await page.getByLabel('昵称').fill('保留下来的草稿');
  const save = page.getByRole('button', { name: '保存更改' });
  const file = page.locator('input[type="file"]');
  await file.setInputFiles({
    name: 'fixture.png',
    mimeType: 'image/png',
    buffer: Buffer.from('fixture'),
  });

  profile = false;
  await save.click();
  await expect(page.getByText('当前暂不允许修改个人资料。').first()).toBeVisible();
  await expect(save).toBeDisabled();
  await expect(page.getByLabel('昵称')).toHaveValue('保留下来的草稿');
  const upload = page.getByRole('button', { name: '上传头像' });
  await expect(upload).toBeEnabled();
  avatar = false;
  await upload.click();
  await expect(page.getByText('当前暂不允许上传头像。').first()).toBeVisible();
  await expect(upload).toBeDisabled();
  await expect(page.getByText('fixture.png')).toBeVisible();
  await expect(page.getByRole('menuitem', { name: '安全设置' })).toBeVisible();
  expect(profileWrites).toBe(1);
  expect(avatarWrites).toBe(1);

  fail = true;
  await visible(page);
  await expect(page.getByText('暂时无法读取个人操作设置。')).toBeVisible();
  await expect(upload).toBeDisabled();
  profile = true;
  avatar = true;
  fail = false;
  await visible(page);
  await expect(upload).toBeEnabled();
  expect(profileWrites).toBe(1);
  expect(avatarWrites).toBe(1);
  await upload.click();
  await expect(page.getByText('头像已更新。')).toBeVisible();
  await expect(page.getByLabel('昵称')).toHaveValue('保留下来的草稿');
  await save.click();
  await expect(page.getByText('资料已保存。')).toBeVisible();
  expect(profileWrites).toBe(2);
  expect(avatarWrites).toBe(2);
});

test('saving a feature setting reads the committed policy immediately', async ({ page }) => {
  let value = {
    allow_avatar_upload: true,
    allow_profile_update: true,
    allow_submission: true,
    allow_issue_feedback: true,
  };
  let revision = '9007199254740997';
  const policyReads: boolean[] = [];
  const row = () => ({
    key: 'site.features',
    value,
    revision,
    is_public: false,
    updated_at: '2026-12-21T04:00:00Z',
  });
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      switch (new URL(route.request().url()).pathname) {
        case '/api/users/me':
          return reply(route, {
            id: 8,
            username: 'fixture',
            nickname: '运营员',
            roles: [],
            perms: ['system_config:view', 'system_config:update'],
            password_initialized: true,
            profile: {},
            stats: { submission_count: 0, solved_count: 0, ac_count: 0 },
          });
        case '/api/admin/system-configs':
          return reply(route, [row()]);
        case '/api/admin/system-configs/site.features': {
          const body = route.request().postDataJSON() as {
            expected_revision: string;
            value: typeof value;
          };
          expect(body.expected_revision).toBe(revision);
          value = body.value;
          revision = (BigInt(revision) + 1n).toString();
          return reply(route, row());
        }
        case '/api/system/feature-policy':
          policyReads.push(value.allow_profile_update);
          return reply(route, value);
        default:
          return reply(route, null, 404, 'NOT_FOUND');
      }
    },
  );
  await page.goto('/admin/system-settings/features');
  const toggle = page.getByRole('switch', { name: '允许修改个人资料' });
  await expect(toggle).toBeChecked();
  expect(policyReads).toEqual([]);
  for (const expected of [false, true]) {
    await toggle.press('Space');
    await page.getByRole('button', { name: '保存设置' }).click();
    await expect(page.getByText('设置已保存。')).toBeVisible();
    await expect.poll(() => policyReads.at(-1)).toBe(expected);
  }
  expect(policyReads).toEqual([false, true]);
});
