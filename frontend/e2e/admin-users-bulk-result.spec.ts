import { expect, test, type Download, type Page, type Route } from '@playwright/test';
import { read } from 'xlsx';
import type { components } from '../src/api/generated/schema';

type Request = components['schemas']['BatchImportUsersRequest'];
const names = ['fixture_first', 'fixture_second'];
const nickname = '=1+1';
const operator = { id: 77, roles: [], perms: ['user:create'] };
const time = '2026-12-21T02:20:00Z';

function response(rows = [...names].reverse()) {
  return {
    created_count: rows.length,
    items: rows.map((username, index) => ({
      user: { id: index + 1, username, nickname, expire_at: null, password_initialized: false },
    })),
  };
}

function reply(route: Route, data: unknown, status = 200) {
  return route.fulfill({
    status,
    json: {
      code: status === 409 ? 'USER_ALREADY_EXISTS' : status < 400 ? 'OK' : 'PERM_FORBIDDEN',
      trace_id: 'bulk-result-fixture',
      data,
    },
  });
}

async function openPreview(page: Page) {
  await page.goto('/admin/users/import?mode=generate');
  await page.getByPlaceholder('每行一个用户名').fill(names.join('\n'));
  await page.getByRole('button', { name: '预览并导入' }).click();
}

async function readDownload(download: Download) {
  try {
    const stream = await download.createReadStream();
    const chunks: Buffer[] = [];
    for await (const chunk of stream) chunks.push(Buffer.from(chunk));
    return read(Buffer.concat(chunks), { type: 'buffer' }).Sheets['账号'];
  } finally {
    await download.delete();
  }
}

async function prepareRandom(page: Page, profile?: (route: Route) => Promise<void>) {
  const submitted = new Map<string, string>();
  const listReads: string[] = [];
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      const url = new URL(route.request().url());
      if (url.pathname === '/api/admin/users') listReads.push(url.pathname);
      return reply(route, null, 404);
    },
  );
  await page.route('**/api/users/me', profile ?? ((route) => reply(route, operator)));
  await page.route('**/api/admin/users/import', (route) => {
    const body: Request = route.request().postDataJSON();
    for (const { username, password } of body.items) {
      if (password) submitted.set(username, password);
    }
    return reply(route, response(), 201);
  });
  await openPreview(page);
  await page.getByRole('button', { name: '确认导入' }).click();
  const result = page.getByRole('dialog', { name: '导入结果' });
  await expect(result).toBeVisible();
  return { result, submitted, listReads };
}

test.use({ trace: 'off', screenshot: 'off', video: 'off' });

test('ordinary exports project account metadata and preserve formula-like text', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => reply(route, null, 404),
  );
  await page.route('**/api/users/me', (route) => reply(route, operator));
  await page.route('**/api/admin/users/import', (route) => reply(route, response(), 201));
  await openPreview(page);
  await expect(page.getByRole('button', { name: '下载账号 Excel' })).toHaveCount(0);
  await page.getByRole('button', { name: '确认导入' }).click();
  const result = page.getByRole('dialog', { name: '导入结果' });
  const download = page.waitForEvent('download');
  await result.getByRole('button', { name: '下载账号 Excel' }).click();
  const workbook = await readDownload(await download);
  expect(workbook?.C2?.t === 's' && workbook.C2.v === nickname && !workbook.C2.f).toBe(true);
  expect(workbook?.['!ref']).toBe('A1:E3');
  await result.getByRole('button', { name: '复制账号 JSON' }).click();
  await expect(result.getByRole('status')).toContainText('已复制');
  const text = await page.evaluate(() => navigator.clipboard.readText());
  const parsed = JSON.parse(text);
  expect(parsed).toEqual([
    { id: 2, username: names[0], nickname, expire_at: null, need_change_password: true },
    { id: 1, username: names[1], nickname, expire_at: null, need_change_password: true },
  ]);
});

test('explicit confirmation downloads only current matched random values once', async ({
  page,
}) => {
  const { result, submitted, listReads } = await prepareRandom(page);
  let downloads = 0;
  page.on('download', () => {
    downloads += 1;
  });
  await result.getByRole('button', { name: '下载随机初始值 Excel' }).click();
  await expect(result.getByText(/文件保存在应用之外/)).toBeVisible();
  expect(downloads).toBe(0);
  await result.getByRole('button', { name: '取消下载' }).click();
  expect(downloads).toBe(0);
  await result.getByRole('button', { name: '下载随机初始值 Excel' }).click();
  const checked = page.waitForResponse('**/api/users/me');
  const downloaded = page.waitForEvent('download');
  await result.getByRole('button', { name: '确认下载随机初始值' }).click();
  expect((await checked).ok()).toBe(true);
  const workbook = await readDownload(await downloaded);
  expect(workbook?.['!ref']).toBe('A1:B3');
  const matched = names.every((name, index) => {
    const line = index + 2;
    const value = workbook?.[`B${line}`];
    return (
      workbook?.[`A${line}`]?.v === name &&
      value?.t === 's' &&
      !value?.f &&
      typeof value.v === 'string' &&
      value.v === submitted.get(name)
    );
  });
  submitted.clear();
  expect(matched).toBe(true);
  await expect(result.getByRole('button', { name: '下载随机初始值 Excel' })).toHaveCount(0);
  await expect(result.getByRole('button', { name: '下载账号 Excel' })).toBeEnabled();
  expect(downloads).toBe(1);
  expect(listReads).toEqual([]);
});

for (const rejection of ['expired', 'permission-lost', 'other-account', 'closed'] as const) {
  test(`a pending export stops when the result is ${rejection}`, async ({ page }) => {
    await page.clock.setFixedTime(new Date(time));
    let reads = 0;
    let allowResponse: (() => void) | undefined;
    const { result, submitted } = await prepareRandom(page, async (route) => {
      reads += 1;
      if (reads === 1) return reply(route, operator);
      await new Promise<void>((resolve) => {
        allowResponse = resolve;
      });
      if (rejection === 'permission-lost') return reply(route, { ...operator, perms: [] });
      if (rejection === 'other-account') return reply(route, { ...operator, id: 88 });
      return reply(route, operator);
    });
    submitted.clear();
    let downloads = 0;
    page.on('download', () => {
      downloads += 1;
    });
    const sensitive = result.getByRole('button', { name: '下载随机初始值 Excel' });
    await sensitive.click();
    await result.getByRole('button', { name: '确认下载随机初始值' }).click();
    await expect.poll(() => reads).toBe(2);
    await expect(sensitive).toBeDisabled();
    const released = page.waitForResponse('**/api/users/me');
    if (rejection === 'expired')
      await page.clock.setFixedTime(new Date(Date.parse(time) + 300_000));
    if (rejection === 'closed')
      await result.getByRole('button', { name: '关闭', exact: true }).last().click();
    allowResponse?.();
    await released;
    if (rejection === 'expired') await expect(result.getByRole('alert')).toContainText('已过期');
    else await expect(result).toHaveCount(0);
    await expect(sensitive).toHaveCount(0);
    expect(downloads).toBe(0);
  });
}

for (const rejected of ['identity', 'count', 'failure'] as const) {
  test(`a ${rejected} batch offers no export and does not replay`, async ({ page }) => {
    const invalid = response();
    let requests = 0;
    await page.route(
      (url) => url.pathname.startsWith('/api/'),
      (route) => reply(route, null, 404),
    );
    await page.route('**/api/users/me', (route) => reply(route, operator));
    await page.route('**/api/admin/users/import', (route) => {
      requests += 1;
      if (rejected === 'failure') return reply(route, null, 409);
      if (rejected === 'count') return reply(route, { ...invalid, created_count: 1 }, 201);
      return reply(route, response([names[0] ?? '', 'fixture_outside']), 201);
    });
    await openPreview(page);
    await page.getByRole('button', { name: '确认导入' }).click();
    const pending = page.getByRole('alert');
    await expect(pending).toContainText(
      rejected === 'failure' ? '用户名已存在' : '未能确认创建结果',
    );
    await expect(page.getByRole('dialog', { name: '导入结果' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /下载|复制账号/ })).toHaveCount(0);
    expect(requests).toBe(1);
  });
}

test('leaving during submission discards a late successful batch', async ({ page }) => {
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => reply(route, null, 404),
  );
  await page.route('**/api/users/me', (route) => reply(route, operator));
  let release: (() => void) | undefined;
  await page.route('**/api/admin/users/import', async (route) => {
    await new Promise<void>((resolve) => {
      release = resolve;
    });
    return reply(route, response(), 201);
  });
  await openPreview(page);
  await page.getByRole('button', { name: '确认导入' }).click();
  await expect.poll(() => !!release).toBe(true);
  await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
  const received = page.waitForResponse('**/api/admin/users/import');
  release?.();
  await received;
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByRole('button', { name: /下载|复制账号/ })).toHaveCount(0);
});
