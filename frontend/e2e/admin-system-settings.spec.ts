import { expect, test, type Page, type Route } from '@playwright/test';

const root = '/admin/system-settings';
type Key = 'site.basic' | 'home.banners' | 'auth.policy' | 'site.features';

interface Setting {
  key: Key;
  value: Record<string, unknown>;
  revision: string;
  is_public: boolean;
  updated_at: string;
}
function row(key: Key, value: Record<string, unknown>, is_public = true): Setting {
  return {
    key,
    value,
    revision: '9007199254740997',
    is_public,
    updated_at: '2026-12-21T04:00:00Z',
  };
}
function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({
    status,
    json: { code, message: code, trace_id: 'b4-system-settings', data },
  });
}

async function fixture(page: Page, permissions: string[] | null) {
  const rows = {
    'site.basic': row('site.basic', {
      site_name: '合成站点',
      subtitle: '合成副标题',
      footer: '合成页脚',
    }),
    'home.banners': row('home.banners', { items: [] }),
    'auth.policy': row('auth.policy', { allow_register: true, require_student_no: false }),
    'site.features': row(
      'site.features',
      {
        allow_avatar_upload: false,
        allow_profile_update: true,
        allow_submission: true,
        allow_issue_feedback: true,
      },
      false,
    ),
  };
  const records = {
    rows,
    readCount: 0,
    puts: [] as { key: string; body: Record<string, unknown> }[],
    putStatus: 200,
    minimalReceipt: false,
  };
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    async (route) => {
      const { pathname } = new URL(route.request().url());
      const method = route.request().method();
      if (pathname === '/api/users/me') {
        return permissions
          ? reply(route, {
              id: 77,
              username: 'fixture',
              nickname: '运营员',
              roles: [],
              perms: permissions,
              password_initialized: true,
            })
          : reply(route, null, 401, 'AUTH_UNAUTHORIZED');
      }
      if (pathname === '/api/admin/system-configs') {
        records.readCount++;
        return reply(route, Object.values(rows));
      }
      if (method === 'PUT' && pathname.startsWith('/api/admin/system-configs/')) {
        const key = pathname.split('/').at(-1) ?? '';
        expect(Object.hasOwn(rows, key)).toBe(true);
        const current = rows[key as Key];
        const body: Record<string, unknown> = route.request().postDataJSON();
        records.puts.push({ key, body });
        if (records.putStatus === 403) return reply(route, null, 403, 'PERM_FORBIDDEN');
        if (records.putStatus === 400) return reply(route, null, 400, 'VALIDATION_FAILED');
        if (body.expected_revision !== current.revision)
          return reply(route, null, 409, 'CONFIG_REVISION_CONFLICT');
        current.value = body.value as Record<string, unknown>;
        current.revision = (BigInt(current.revision) + 1n).toString();
        return reply(route, records.minimalReceipt ? { key } : current);
      }
      return reply(route, null, 404, 'NOT_FOUND');
    },
  );
  return records;
}

const viewer = ['system_config:view'];
const editor = [...viewer, 'system_config:update'];

test('settings default route, all four group routes, breadcrumbs and read-only access', async ({
  page,
}) => {
  const state = await fixture(page, viewer);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(root);
  await expect(page).toHaveURL(new RegExp(`${root}/site$`));
  await expect(page.getByRole('heading', { name: '站点基础' })).toBeVisible();
  await expect(page.getByLabel('站点名称（必填）')).toHaveValue('合成站点');
  await expect(page.getByLabel('站点名称（必填）')).toBeDisabled();
  await expect(page.getByRole('button', { name: '保存设置' })).toHaveCount(0);
  for (const [title, segment] of [
    ['首页 Banner', 'banners'],
    ['注册策略', 'registration'],
    ['功能开关', 'features'],
    ['站点基础', 'site'],
  ]) {
    await page.locator('aside').getByRole('link', { name: title }).click();
    await expect(page).toHaveURL(new RegExp(`${root}/${segment}$`));
    await expect(
      page.getByRole('navigation', { name: '管理面包屑' }).getByText(title, { exact: true }),
    ).toBeVisible();
    await expect(page.getByRole('heading', { name: title, exact: true })).toBeVisible();
  }
  await page.goto(`${root}/banners`);
  await expect(page.getByRole('button', { name: /上传|添加|保存/ })).toHaveCount(0);
  expect(state.puts).toHaveLength(0);
});

for (const [description, perms] of [
  ['write-only', ['system_config:update']],
  ['no settings rights', ['notice:view']],
  ['anonymous', null],
] as const) {
  test(`${description} cannot use the settings page or read management values`, async ({
    page,
  }) => {
    const state = await fixture(page, perms && [...perms]);
    await page.goto(`${root}/features`);
    await expect(page).toHaveURL(perms ? /\/forbidden$/ : /\/login\?redirect=/);
    await expect(page.getByRole('heading', { name: '功能开关' })).toHaveCount(0);
    await expect(page.getByText(/系统设置菜单/)).toHaveCount(0);
    expect(state.readCount).toBe(0);
  });
}

test('saves only the active key with the exact received version and can reopen a switch', async ({
  page,
}) => {
  const state = await fixture(page, editor);
  await page.goto(`${root}/features`);
  await expect(page.getByRole('switch', { name: '允许上传头像' })).not.toBeChecked();
  await page.getByRole('switch', { name: '允许上传头像' }).press('Space');
  await expect(page.getByRole('switch', { name: '允许上传头像' })).toBeChecked();
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.puts).toEqual([
    {
      key: 'site.features',
      body: {
        expected_revision: '9007199254740997',
        value: {
          allow_avatar_upload: true,
          allow_profile_update: true,
          allow_submission: true,
          allow_issue_feedback: true,
        },
      },
    },
  ]);
  await expect(page.getByText('版本 9007199254740998')).toBeVisible();
  expect(state.rows['site.features'].is_public).toBe(false);

  await page.goto(`${root}/registration`);
  await page.getByRole('switch', { name: '注册时必填学号' }).press('Space');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.puts.at(-1)).toEqual({
    key: 'auth.policy',
    body: {
      expected_revision: '9007199254740997',
      value: { allow_register: true, require_student_no: true },
    },
  });
});

test('reports validation, then clears protected data and draft after save permission is rejected', async ({
  page,
}) => {
  const state = await fixture(page, editor);
  await page.goto(root);
  const title = page.getByLabel('站点名称（必填）');
  await title.fill('');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('请输入站点名称。')).toBeVisible();
  expect(state.puts).toHaveLength(0);

  state.putStatus = 400;
  await title.fill('未提交的私有草稿');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('输入未通过服务端校验，请检查内容后重试。')).toBeVisible();
  await expect(title).toHaveValue('未提交的私有草稿');
  state.putStatus = 403;
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('保存被拒绝。请检查权限后重新进入设置。')).toBeVisible();
  await expect(title).toHaveCount(0);
  await expect(page.getByText(/9007199254740997|设置已保存/)).toHaveCount(0);
  expect(state.puts).toHaveLength(2);
});

test('a minimal receipt confirms the write and clears previous readable data', async ({ page }) => {
  const state = await fixture(page, editor);
  state.minimalReceipt = true;
  await page.goto(root);
  await page.getByLabel('站点名称（必填）').fill('成功后的新名称');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('保存已确认。当前权限无法读取配置详情。')).toBeVisible();
  await expect(page.getByLabel('站点名称（必填）')).toHaveCount(0);
  await expect(page.getByText(/9007199254740997|9007199254740998/)).toHaveCount(0);
  expect(state.puts).toHaveLength(1);
});

test('conflict confirmation retains the local change and keeps server-only fields', async ({
  page,
}) => {
  const state = await fixture(page, editor);
  await page.goto(root);
  await page.getByLabel('站点名称（必填）').fill('本地名称');
  state.rows['site.basic'].revision = '9007199254740998';
  state.rows['site.basic'].value = { ...state.rows['site.basic'].value, subtitle: '服务器副标题' };
  await page.getByRole('button', { name: '保存设置' }).click();
  const conflict = page.getByRole('region', { name: '保存冲突' });
  await expect(conflict.getByText('服务器副标题')).toBeVisible();
  await expect(conflict.getByText('确认后采用服务器值')).toBeVisible();
  await expect(conflict.getByText('确认后采用草稿')).toBeVisible();
  expect(state.puts).toHaveLength(1);
  await conflict.getByRole('button', { name: '确认并再次保存' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.puts.at(-1)?.body).toEqual({
    expected_revision: '9007199254740998',
    value: { site_name: '本地名称', subtitle: '服务器副标题', footer: '合成页脚' },
  });
});

for (const width of [1440, 390]) {
  for (const theme of ['light', 'dark']) {
    test(`settings usable at ${width}px in ${theme} mode with keyboard`, async ({ page }, info) => {
      await page.setViewportSize({ width, height: 900 });
      if (theme === 'dark') {
        await page.addInitScript(() => {
          if (document.documentElement) document.documentElement.classList.add('app-dark');
          else
            document.addEventListener(
              'DOMContentLoaded',
              () => document.documentElement.classList.add('app-dark'),
              { once: true },
            );
        });
      }
      await fixture(page, editor);
      await page.goto(root);
      await expect(page.getByLabel('站点名称（必填）')).toHaveValue('合成站点');
      if (width === 390) {
        const menu = page.getByText('系统设置菜单', { exact: true });
        await expect(page.locator('aside').getByRole('link', { name: '功能开关' })).toHaveCount(0);
        await menu.focus();
        await page.keyboard.press('Enter');
        const nav = page.getByRole('navigation', { name: '系统设置分组' });
        await expect(nav.getByRole('link', { name: '站点基础' })).toHaveAttribute(
          'aria-current',
          'page',
        );
        const target = nav.getByRole('link', { name: '功能开关' });
        await target.focus();
        await expect(target).toBeFocused();
        await page.keyboard.press('Enter');
      } else {
        const target = page.locator('aside').getByRole('link', { name: '功能开关' });
        await target.focus();
        await page.keyboard.press('Enter');
      }
      const toggle = page.getByRole('switch', { name: '允许上传头像' });
      await expect(toggle).not.toBeChecked();
      await toggle.focus();
      await page.keyboard.press('Space');
      await expect(toggle).toBeChecked();
      await page.keyboard.press('Tab');
      await expect(page.getByRole('switch', { name: '允许修改个人资料' })).toBeFocused();
      await expect(page.locator('#nprogress')).toHaveCount(0);
      expect(
        await page.locator('main').evaluate((element) => ({
          main: element.scrollWidth <= element.clientWidth,
          document: document.documentElement.scrollWidth <= window.innerWidth,
        })),
      ).toEqual({ main: true, document: true });
      await page.screenshot({
        path: info.outputPath(`settings-${width}-${theme}.png`),
        animations: 'disabled',
      });
    });
  }
}

test('malformed stored booleans are rendered as text and only a confirmed repair writes', async ({
  page,
}, info) => {
  const state = await fixture(page, editor);
  const marker = '<img data-malformed-fixture>';
  state.rows['site.features'].value = {
    allow_avatar_upload: null,
    allow_issue_feedback: false,
    legacy: marker,
  };
  await page.goto(`${root}/features`);
  const repair = page.getByRole('region', { name: '异常配置' });
  await expect(repair.getByLabel('原始配置')).toContainText('"allow_avatar_upload": null');
  await expect(repair.getByLabel('原始配置')).toContainText(marker);
  await expect(page.locator('[data-malformed-fixture]')).toHaveCount(0);
  await expect(page.getByRole('switch', { name: '允许问题反馈' })).not.toBeChecked();
  await expect(page.getByRole('switch', { name: '允许提交评测' })).toBeChecked();
  await expect(page.getByRole('button', { name: '保存设置' })).toHaveCount(0);
  await page.getByRole('switch', { name: '允许上传头像' }).press('Space');
  await expect(repair.getByLabel('本次提交的修复值')).toContainText('"allow_avatar_upload": false');
  expect(state.puts).toHaveLength(0);
  await repair.screenshot({
    path: info.outputPath('malformed-config-repair.png'),
    animations: 'disabled',
  });
  await repair.getByRole('button', { name: '确认修复并保存' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.puts).toEqual([
    {
      key: 'site.features',
      body: {
        expected_revision: '9007199254740997',
        value: {
          allow_avatar_upload: false,
          allow_profile_update: true,
          allow_submission: true,
          allow_issue_feedback: false,
        },
      },
    },
  ]);
});

test('a viewer can read malformed banner items without editing or repairing', async ({ page }) => {
  const state = await fixture(page, viewer);
  state.rows['home.banners'].value = { items: { unexpected: '保留存量值' } };
  await page.goto(`${root}/banners`);
  const repair = page.getByRole('region', { name: '异常配置' });
  await expect(repair.getByLabel('原始配置')).toContainText('保留存量值');
  await expect(
    page.getByRole('button', { name: /确认修复|保存设置|添加 Banner|重试上传/ }),
  ).toHaveCount(0);
  expect(state.puts).toHaveLength(0);
});

test('a conflict exposes each new malformed revision before a fresh repair confirmation', async ({
  page,
}) => {
  const state = await fixture(page, editor);
  await page.goto(`${root}/registration`);
  await page.getByRole('switch', { name: '开放注册' }).press('Space');
  state.rows['auth.policy'].revision = '9007199254740998';
  state.rows['auth.policy'].value = { allow_register: true, require_student_no: '第一份异常' };
  await page.getByRole('button', { name: '保存设置' }).click();
  const repair = page.getByRole('region', { name: '异常配置' });
  await expect(repair.getByLabel('原始配置')).toContainText('第一份异常');
  await expect(repair.getByLabel('本次提交的修复值')).toContainText('"allow_register": false');
  await expect(page.getByRole('button', { name: '确认并再次保存' })).toHaveCount(0);
  expect(state.puts).toHaveLength(1);

  state.rows['auth.policy'].revision = '9007199254740999';
  state.rows['auth.policy'].value = { allow_register: true, require_student_no: '第二份异常' };
  await repair.getByRole('button', { name: '确认修复并保存' }).click();
  await expect(repair.getByLabel('原始配置')).toContainText('第二份异常');
  await expect(repair.getByLabel('原始配置')).not.toContainText('第一份异常');
  expect(state.puts).toHaveLength(2);
  expect(state.puts[1]?.body.expected_revision).toBe('9007199254740998');

  await repair.getByRole('button', { name: '确认修复并保存' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.puts.at(-1)).toEqual({
    key: 'auth.policy',
    body: {
      expected_revision: '9007199254740999',
      value: { allow_register: false, require_student_no: false },
    },
  });
});

test('allowed missing flags and explicit false save without an anomaly confirmation', async ({
  page,
}) => {
  const state = await fixture(page, editor);
  state.rows['auth.policy'].value = { allow_register: false };
  await page.goto(`${root}/registration`);
  await expect(page.getByRole('switch', { name: '开放注册' })).not.toBeChecked();
  await expect(page.getByRole('switch', { name: '注册时必填学号' })).not.toBeChecked();
  await expect(page.getByRole('region', { name: '异常配置' })).toHaveCount(0);
  await page.getByRole('switch', { name: '注册时必填学号' }).press('Space');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.puts.at(-1)?.body.value).toEqual({
    allow_register: false,
    require_student_no: true,
  });
});
