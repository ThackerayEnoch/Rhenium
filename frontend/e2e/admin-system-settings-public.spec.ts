import { expect, test, type Page, type Route } from '@playwright/test';

const root = '/admin/system-settings';
const media = '/api/uploads/site/banner-fixture.png';
const tinyPng = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLbtAAAAABJRU5ErkJggg==',
  'base64',
);
type Key = 'site.basic' | 'home.banners';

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
  };
  const records = {
    rows,
    uploads: 0,
    publicReads: 0,
    puts: [] as { key: string; body: Record<string, unknown> }[],
    readStatus: 200,
    publicStatus: 200,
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
        if (records.readStatus !== 200)
          return reply(route, null, records.readStatus, 'SERVICE_UNAVAILABLE');
        return reply(route, Object.values(rows));
      }
      if (method === 'PUT' && pathname.startsWith('/api/admin/system-configs/')) {
        const key = pathname.split('/').at(-1) ?? '';
        expect(Object.hasOwn(rows, key)).toBe(true);
        const current = rows[key as Key];
        const body: Record<string, unknown> = route.request().postDataJSON();
        records.puts.push({ key, body });
        if (body.expected_revision !== current.revision)
          return reply(route, null, 409, 'CONFIG_REVISION_CONFLICT');
        current.value = body.value as Record<string, unknown>;
        current.revision = (BigInt(current.revision) + 1n).toString();
        return reply(route, current);
      }
      if (pathname === '/api/admin/uploads/site' && method === 'POST') {
        expect(route.request().headers()['content-type']).toMatch(
          /^multipart\/form-data; boundary=/,
        );
        expect(route.request().postData()).toContain('name="file"; filename="example.png"');
        records.uploads++;
        return reply(
          route,
          {
            url: media,
            filename: 'banner-fixture.png',
            content_type: 'image/png',
            size_bytes: tinyPng.length,
          },
          201,
        );
      }
      if (pathname === '/api/auth/site-info') {
        const basic = rows['site.basic'];
        return reply(
          route,
          basic.is_public
            ? {
                site_name: (basic.value.site_name as string | undefined) ?? null,
                subtitle: (basic.value.subtitle as string | undefined) ?? null,
              }
            : { site_name: null, subtitle: null },
        );
      }
      if (pathname === '/api/auth/registration-policy') {
        return reply(route, {
          allow_register: true,
          require_student_no: false,
          allow_legacy_login: false,
        });
      }
      if (pathname === '/api/system/config') {
        records.publicReads++;
        const visible = Object.fromEntries(
          Object.values(rows)
            .filter((entry) => entry.is_public)
            .map(({ key, value }) => [key, value]),
        );
        return reply(
          route,
          visible,
          records.publicStatus,
          records.publicStatus === 200 ? 'OK' : 'SERVICE_UNAVAILABLE',
        );
      }
      if (pathname === '/api/notices') {
        return reply(route, {
          items: [
            {
              id: 93,
              title: '现有系统公告',
              content: '示例',
              author_id: 77,
              is_pinned: false,
              is_visible: true,
              pin_priority: 0,
              created_at: '2026-12-21T02:00:00Z',
              updated_at: '2026-12-21T02:00:00Z',
            },
          ],
          page: 1,
          page_size: 5,
          total: 1,
        });
      }
      if (pathname.startsWith('/api/uploads/site/') && !pathname.includes('broken')) {
        return route.fulfill({ body: tinyPng, contentType: 'image/png' });
      }
      return reply(route, null, 404, 'NOT_FOUND');
    },
  );
  return records;
}

const editor = ['system_config:view', 'system_config:update'];

test('private site values stay private and save refreshes public brand without touching announcements', async ({
  page,
}, info) => {
  const state = await fixture(page, editor);
  await page.goto('/');
  await expect(page.getByRole('link', { name: '合成站点 首页' })).toBeVisible();
  await expect(page).toHaveTitle('合成站点 在线评测系统');
  await expect(page.getByText('合成副标题')).toBeVisible();
  await expect(page.getByText('现有系统公告')).toBeVisible();
  await expect(page.getByText('合成页脚')).toBeVisible();
  await page.goto(root);
  await expect(page).toHaveTitle('功能设置 - 合成站点');
  const before = state.publicReads;
  await page.getByLabel('站点名称（必填）').fill('即时生效的品牌');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  await expect.poll(() => state.publicReads).toBeGreaterThan(before);
  await expect(page).toHaveTitle('功能设置 - 即时生效的品牌');
  await page.locator('aside').getByRole('link', { name: '即时生效的品牌 首页' }).click();
  await expect(page.getByRole('link', { name: '即时生效的品牌 首页' })).toBeVisible();
  await expect(page).toHaveTitle('即时生效的品牌 在线评测系统');
  await expect(page.getByText('现有系统公告')).toBeVisible();
  await expect(page.locator('#nprogress')).toHaveCount(0);
  await page.screenshot({
    path: info.outputPath('public-brand-and-announcement.png'),
    animations: 'disabled',
  });

  state.rows['site.basic'].is_public = false;
  await page.goto(root);
  await expect(page.getByText('此配置未公开，保存后仍仅后台可见。')).toBeVisible();
  await page.getByLabel('站点名称（必填）').fill('存量私有站点');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.rows['site.basic'].is_public).toBe(false);
  expect(state.puts.at(-1)?.body).not.toHaveProperty('is_public');
  await page.locator('aside').getByRole('link', { name: 'Rhenium 首页' }).click();
  await expect(page.getByRole('link', { name: 'Rhenium 首页' })).toBeVisible();
  await expect(page).toHaveTitle('Rhenium 在线评测系统');
  await expect(page.getByText('存量私有站点')).toHaveCount(0);
  await expect(page.getByText('合成副标题')).toHaveCount(0);
});

test('anonymous login and register pages synchronize with configured public site name and document title', async ({
  page,
}) => {
  await fixture(page, null);
  await page.goto('/login');
  await expect(page.getByRole('heading', { name: '欢迎来到 合成站点!' })).toBeVisible();
  await expect(page.getByRole('link', { name: '合成站点 首页' })).toBeVisible();
  await expect(page).toHaveTitle('登录 - 合成站点');
  await page.goto('/register');
  await expect(page.getByRole('heading', { name: '创建 合成站点 账户' })).toBeVisible();
  await expect(page).toHaveTitle('注册 - 合成站点');
});

test('keeps uploaded banner through a conflict and failed reread, then publishes in saved order', async ({
  page,
}, info) => {
  const state = await fixture(page, editor);
  state.rows['home.banners'].value = {
    items: [
      { image_url: '/api/uploads/site/previous.png', title: '第一张存量图', link_url: '/problems' },
    ],
  };
  await page.goto(`${root}/banners`);
  await page.getByRole('button', { name: '添加 Banner' }).click();
  await page
    .getByLabel('上传第 2 张图片')
    .setInputFiles({ name: 'example.png', mimeType: 'image/png', buffer: tinyPng });
  await expect(page.getByText('图片已上传。保存设置后将在首页显示。')).toBeVisible();
  await page.getByLabel('标题', { exact: true }).nth(1).fill('新上传的展示图');
  await expect(page.getByRole('img', { name: '新上传的展示图' })).toHaveAttribute('src', media);
  await page.getByLabel('跳转地址').nth(1).fill('javascript:alert(1)');
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('请检查第 2 张 Banner 的图片地址及跳转地址。')).toBeVisible();
  expect(state.puts).toHaveLength(0);
  await page.getByLabel('跳转地址').nth(1).fill('/contests');
  await page.getByRole('button', { name: '上移第 2 张' }).click();
  expect(state.rows['home.banners'].value.items).toHaveLength(1);

  state.rows['home.banners'].revision = '9007199254741000';
  state.rows['home.banners'].value = {
    items: [{ image_url: '/api/uploads/site/concurrent.png', title: '另一个编辑的图' }],
  };
  state.readStatus = 503;
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText('无法重读服务器版本，草稿已保留。请重试读取。')).toBeVisible();
  await expect(page.getByText('版本 9007199254740997')).toBeVisible();
  await expect(page.getByLabel('图片地址').first()).toHaveValue(media);
  await expect(page.getByRole('button', { name: '确认并再次保存' })).toHaveCount(0);
  expect(state.puts).toHaveLength(1);

  state.readStatus = 200;
  await page.getByRole('button', { name: '重读服务器版本' }).click();
  const conflict = page.getByRole('region', { name: '保存冲突' });
  await expect(conflict.getByText(/另一个编辑的图/)).toBeVisible();
  await expect(conflict.getByText(/banner-fixture.png/)).toBeVisible();
  expect(state.puts).toHaveLength(1);
  await expect(page.locator('#nprogress')).toHaveCount(0);
  await page.screenshot({
    path: info.outputPath('settings-banner-conflict.png'),
    animations: 'disabled',
  });
  await conflict.getByRole('button', { name: '确认并再次保存' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.uploads).toBe(1);
  expect(state.puts).toHaveLength(2);
  expect(state.puts[1]?.body).toMatchObject({
    expected_revision: '9007199254741000',
    value: {
      items: [
        { image_url: media, title: '新上传的展示图', link_url: '/contests' },
        {
          image_url: '/api/uploads/site/previous.png',
          title: '第一张存量图',
          link_url: '/problems',
        },
      ],
    },
  });
  await page.locator('aside').getByRole('link', { name: '合成站点 首页' }).click();
  await expect(page.getByRole('img', { name: '新上传的展示图' })).toHaveAttribute('src', media);
  await expect(page.getByRole('link', { name: '新上传的展示图' })).toHaveAttribute(
    'href',
    '/contests',
  );
  const next = page.getByRole('button', { name: '下一张' });
  await next.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('img', { name: '第一张存量图' })).toBeVisible();
  await expect(page.getByRole('link', { name: '第一张存量图' })).toHaveAttribute(
    'href',
    '/problems',
  );
});

test('uses safe links and falls back for blocked images, empty or failed public settings', async ({
  page,
}) => {
  const state = await fixture(page, []);
  state.rows['home.banners'].value = {
    items: [
      { image_url: 'javascript:alert(1)', title: '不渲染' },
      { image_url: '/api/uploads/site/broken.png', title: '图片加载失败' },
      {
        image_url: '/api/uploads/site/valid.png',
        title: '安全图片',
        link_url: 'javascript:alert(1)',
      },
    ],
  };
  await page.goto('/');
  await expect(page.getByRole('img', { name: '安全图片' })).toBeVisible();
  await expect(page.getByText('不渲染')).toHaveCount(0);
  await expect(page.getByRole('link', { name: '安全图片' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: '下一张' })).toHaveCount(0);

  state.rows['home.banners'].value = { items: [] };
  await page.reload();
  await expect(page.getByRole('img', { name: '济南大学在线测评系统' })).toBeVisible();
  state.publicStatus = 503;
  await page.reload();
  await expect(page.getByRole('link', { name: 'Rhenium 首页' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'go-judge' })).toBeVisible();
  await expect(page.getByText('现有系统公告')).toBeVisible();
});

test('malformed stored banner items require explicit repair before the exact version is saved', async ({
  page,
}) => {
  const state = await fixture(page, editor);
  state.rows['home.banners'].value = { items: '旧格式', unknown: { kept: '可读原文' } };
  await page.goto(`${root}/banners`);
  const repair = page.getByRole('region', { name: '异常配置' });
  await expect(repair.getByLabel('原始配置')).toContainText('"items": "旧格式"');
  await expect(repair.getByLabel('原始配置')).toContainText('可读原文');
  await page.getByRole('button', { name: '添加 Banner' }).click();
  await expect(repair.getByRole('button', { name: '确认修复并保存' })).toBeDisabled();
  expect(state.puts).toHaveLength(0);
  await page.getByLabel('图片地址').fill(media);
  await page.getByLabel('标题', { exact: true }).fill('修复后的图');
  await expect(repair.getByLabel('本次提交的修复值')).toContainText(media);
  expect(state.puts).toHaveLength(0);
  await repair.getByRole('button', { name: '确认修复并保存' }).click();
  await expect(page.getByText('设置已保存。')).toBeVisible();
  expect(state.puts).toEqual([
    {
      key: 'home.banners',
      body: {
        expected_revision: '9007199254740997',
        value: { items: [{ image_url: media, title: '修复后的图' }] },
      },
    },
  ]);
});

test('a failed public read keeps announcements and exposes a keyboard retry until recovery', async ({
  page,
}, info) => {
  const state = await fixture(page, []);
  state.publicStatus = 503;
  await page.goto('/');
  await expect(page.getByRole('link', { name: 'Rhenium 首页' })).toBeVisible();
  await expect(page.getByRole('img', { name: '济南大学在线测评系统' })).toBeVisible();
  await expect(page.getByText('现有系统公告')).toBeVisible();
  await expect(page.getByText('暂时无法读取站点展示设置。')).toBeVisible();

  state.publicStatus = 200;
  state.rows['home.banners'].value = { items: [{ image_url: media, title: '恢复后的 Banner' }] };
  const reads = state.publicReads;
  const retry = page.getByRole('button', { name: '重试读取站点展示设置' });
  await retry.focus();
  await expect(retry).toBeFocused();
  await page.screenshot({
    path: info.outputPath('public-config-retry.png'),
    animations: 'disabled',
  });
  await page.keyboard.press('Enter');
  await expect(page.getByRole('link', { name: '合成站点 首页' })).toBeVisible();
  await expect(page.getByRole('img', { name: '恢复后的 Banner' })).toBeVisible();
  await expect(retry).toHaveCount(0);
  await expect(page.getByText('暂时无法读取站点展示设置。')).toHaveCount(0);
  await expect(page.getByText('现有系统公告')).toBeVisible();
  expect(state.publicReads).toBe(reads + 1);
});

test('empty, private and missing public presentation stay on fallback without error feedback', async ({
  page,
}) => {
  const state = await fixture(page, []);
  state.rows['site.basic'].is_public = false;
  await page.goto('/');
  await expect.poll(() => state.publicReads).toBeGreaterThan(0);
  await expect(page.getByRole('link', { name: 'Rhenium 首页' })).toBeVisible();
  await expect(page.getByRole('img', { name: '济南大学在线测评系统' })).toBeVisible();
  await expect(page.getByRole('button', { name: '重试读取站点展示设置' })).toHaveCount(0);
  state.rows['home.banners'].is_public = false;
  await page.reload();
  await expect(page.getByRole('img', { name: '济南大学在线测评系统' })).toBeVisible();
  await expect(page.getByRole('button', { name: '重试读取站点展示设置' })).toHaveCount(0);
});
