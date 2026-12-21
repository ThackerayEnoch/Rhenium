import { expect, test, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

const version = '2026-12-21T02:11:31.123456Z';
const policy: components['schemas']['IpStrategyDto'] = {
  ipv4_mode: 'WHITELIST',
  ipv6_mode: 'DENY_ALL',
  ip_scope: 'PRIVATE_ONLY',
  is_enabled: true,
  expire_at: '2030-01-01T00:00:00Z',
  updated_at: version,
  remark: '保留这条备注',
  whitelist: ['192.0.2.2/32', '2001:db8::1/128'],
};
type Write = components['schemas']['UpsertUserIpStrategyRequest'];

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, trace_id: 'fixture-ip', data } });
}

async function setup(page: Page, perms: string[]) {
  const reads: string[] = [];
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      reads.push(new URL(route.request().url()).pathname);
      return reply(route, null, 404);
    },
  );
  await page.route('**/api/users/me', (route) => reply(route, { id: 7, roles: [], perms }));
  return reads;
}

test('read-only strategy filters page on the server without an account-directory request', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 800 });
  const otherReads = await setup(page, ['whitelist:view']);
  const requests: URLSearchParams[] = [];
  await page.route('**/api/admin/ip-strategies?**', (route) => {
    const query = new URL(route.request().url()).searchParams;
    requests.push(query);
    return reply(route, {
      total: 21,
      page: Number(query.get('page')),
      page_size: 10,
      items: [
        {
          ...policy,
          user_id: 9,
          username: 'fixture_read',
          nickname: '只读示例',
          ipv4_cidr_count: 1,
          ipv6_cidr_count: 1,
          status: query.get('status') ?? 'enabled',
        },
      ],
    });
  });
  await page.route('**/api/admin/users/9/ip-strategy', (route) => reply(route, policy));
  await page.goto('/admin/users/ip-strategies');
  await expect(page.getByText('只读示例')).toBeVisible();
  await page.getByRole('button', { name: 'Next Page' }).click();
  await expect.poll(() => requests.at(-1)?.get('page')).toBe('2');
  await page.getByLabel('用户名或昵称前缀').fill('fixture_');
  await page.getByLabel('策略状态').selectOption('expired');
  await expect.poll(() => requests.at(-1)?.get('page')).toBe('1');
  expect(requests.at(-1)?.get('keyword')).toBe('fixture_');
  await page.getByRole('button', { name: '选择规则 fixture_read' }).click();
  await page.getByRole('button', { name: '查看详情' }).click();
  const detail = page.getByRole('dialog', { name: '规则详情' });
  await expect(detail).toContainText('192.0.2.2/32');
  await expect(detail).toContainText('2001:db8::1/128');
  await expect(page.getByRole('button', { name: /编辑规则|禁用策略|重置为放行/ })).toHaveCount(0);
  expect(otherReads).not.toContain('/api/admin/users');
});

test('a manage-only session enters batch without policy or account-directory reads', async ({
  page,
}) => {
  const reads = await setup(page, ['whitelist:manage']);
  await page.goto('/admin/users/ip-strategies');
  await expect(page.getByRole('textbox', { name: '选择导入用户' })).toBeVisible();
  await expect(page.getByLabel('策略状态')).toHaveCount(0);
  expect(reads.filter((path) => path.startsWith('/api/admin/'))).toEqual([]);
});

test('an operator with directory access searches, selects and updates the matching user', async ({
  page,
}) => {
  await setup(page, ['whitelist:view', 'whitelist:manage', 'user:view:all']);
  const searches: URLSearchParams[] = [];
  const detailIds: string[] = [];
  const writes: { id: string; body: Write }[] = [];
  const target = { id: 27, username: 'fixture_matched', nickname: '目录命中账号' };
  const other = { id: 28, username: 'fixture_other', nickname: '目录另一账号' };
  await page.route('**/api/admin/ip-strategies?**', (route) =>
    reply(route, { items: [], total: 0, page: 1, page_size: 10 }),
  );
  await page.route('**/api/admin/users?**', (route) => {
    const query = new URL(route.request().url()).searchParams;
    searches.push(query);
    return reply(route, { items: [other, target], total: 2, page: 1, page_size: 15 });
  });
  await page.route('**/api/admin/users/*/ip-strategy', (route) => {
    const request = route.request();
    const id = new URL(request.url()).pathname.split('/')[4] ?? '';
    if (request.method() === 'PUT') {
      const body: Write = request.postDataJSON();
      writes.push({ id, body });
      return reply(route, { ...policy, ...body });
    }
    detailIds.push(id);
    return reply(route, policy);
  });
  await page.goto('/admin/users/ip-strategies');
  await expect(page.getByRole('textbox', { name: '用户 ID' })).toHaveCount(0);
  await page.getByPlaceholder('搜索用户名/昵称').fill('fixture_');
  await page.getByRole('option', { name: target.nickname }).click();
  expect(searches.at(-1)?.get('keyword')).toBe('fixture_');
  expect(searches.at(-1)?.get('page')).toBe('1');
  await expect(page.getByRole('heading', { name: /fixture_matched 的登录 IP 策略/ })).toBeVisible();
  await page.getByRole('button', { name: '编辑规则' }).click();
  await page.getByRole('button', { name: '保存', exact: true }).click();
  await expect(page.getByRole('dialog', { name: /编辑/ })).toHaveCount(0);
  expect(detailIds).toContain('27');
  expect(detailIds.every((id) => id === '27')).toBe(true);
  expect(writes).toHaveLength(1);
  expect(writes[0]).toMatchObject({ id: '27', body: { expected_updated_at: version } });
});

test('create conflict reloads the winner before versioned disable and reset', async ({ page }) => {
  await setup(page, ['whitelist:view', 'whitelist:manage']);
  const writes: Write[] = [];
  let reads = 0;
  let listReads = 0;
  let current = policy;
  await page.route('**/api/admin/ip-strategies?**', (route) => {
    listReads += 1;
    return reply(route, { items: [], total: 0, page: 1, page_size: 10 });
  });
  await page.route('**/api/admin/users/9/ip-strategy', (route) => {
    if (route.request().method() === 'GET') {
      reads += 1;
      return reply(route, reads === 1 ? { ...policy, updated_at: null, whitelist: [] } : current);
    }
    const body: Write = route.request().postDataJSON();
    writes.push(body);
    if (writes.length === 1) return reply(route, null, 409, 'IP_STRATEGY_VERSION_CONFLICT');
    current = { ...current, ...body, updated_at: `2026-12-21T02:11:3${writes.length}.234567Z` };
    return reply(route, current);
  });
  await page.goto('/admin/users/ip-strategies');
  await page.getByRole('textbox', { name: '用户 ID' }).fill('9');
  await page.getByRole('textbox', { name: '用户 ID' }).press('Enter');
  await page.getByRole('button', { name: '新增IP规则' }).click();
  await page.getByRole('button', { name: '保存', exact: true }).click();
  await expect(page.getByRole('status').filter({ hasText: 'IP 策略已变更' })).toBeVisible();
  expect(writes[0]?.create_only).toBe(true);
  expect(writes[0]?.expected_updated_at).toBeUndefined();
  await expect.poll(() => reads).toBe(2);
  await expect.poll(() => listReads).toBe(2);
  expect(writes).toHaveLength(1);

  await page.getByRole('button', { name: '禁用策略' }).click();
  await expect(page.getByRole('dialog', { name: '确认策略状态' })).toContainText('禁用 9');
  await page.getByRole('button', { name: '确认', exact: true }).click();
  await expect(page.getByRole('button', { name: '启用策略' })).toBeVisible();
  expect(writes[1]).toMatchObject({
    expected_updated_at: version,
    is_enabled: false,
    whitelist: policy.whitelist,
    remark: policy.remark,
    expire_at: policy.expire_at,
  });
  await page.getByRole('button', { name: '重置为放行' }).click();
  await page.getByRole('button', { name: '确认', exact: true }).click();
  await expect.poll(() => writes.length).toBe(3);
  expect(writes[2]).toMatchObject({
    ipv4_mode: 'ALLOW_ALL',
    ipv6_mode: 'ALLOW_ALL',
    ip_scope: 'ALL',
    is_enabled: false,
    expire_at: null,
    remark: policy.remark,
    whitelist: policy.whitelist,
  });
});

async function openWhitelistEditor(page: Page) {
  await setup(page, ['whitelist:view', 'whitelist:manage']);
  const writes: Write[] = [];
  let reads = 0;
  let current = { ...policy, ipv6_mode: 'WHITELIST' as const };
  await page.route('**/api/admin/ip-strategies?**', (route) =>
    reply(route, { items: [], total: 0, page: 1, page_size: 10 }),
  );
  await page.route('**/api/admin/users/9/ip-strategy', (route) => {
    if (route.request().method() === 'GET') {
      reads += 1;
      return reply(route, current);
    }
    const body: Write = route.request().postDataJSON();
    writes.push(body);
    // Emulate the atomic validation and normalization of the real PUT.
    if (body.whitelist.some((value) => /bad-ip|192\.0\.2\.7\/24/.test(value))) {
      return reply(route, null, 400, 'VALIDATION_FAILED');
    }
    current = {
      ...current,
      whitelist: [
        ...new Set(
          body.whitelist.map((value) =>
            value.includes('/') ? value : `${value}/${value.includes(':') ? 128 : 32}`,
          ),
        ),
      ],
    };
    return reply(route, current);
  });
  await page.goto('/admin/users/ip-strategies');
  const user = page.getByRole('textbox', { name: '用户 ID' });
  await user.fill('9');
  await user.press('Enter');
  await page.getByRole('button', { name: '编辑规则' }).click();
  const editor = page.getByRole('dialog', { name: 'IP规则编辑' });
  return {
    editor,
    v4: editor.getByPlaceholder('请输入IP地址或CIDR网段', { exact: true }),
    v6: editor.getByPlaceholder('请输入IPv6地址或CIDR网段', { exact: true }),
    save: editor.getByRole('button', { name: '保存', exact: true }),
    writes,
    reads: () => reads,
  };
}

for (const viewport of [
  { width: 1280, height: 800 },
  { width: 390, height: 800 },
]) {
  test(`saving keeps pending IPv4 and IPv6 entries at ${viewport.width}px`, async ({ page }) => {
    await page.setViewportSize(viewport);
    const { editor, v4, v6, save, writes, reads } = await openWhitelistEditor(page);
    await v4.fill('192.0.2.3');
    await v4.press('Enter');
    await v4.fill('192.0.2.3, 192.0.2.4，192.0.2.5');
    await v6.fill('2001:db8::2');
    await save.click();
    await expect.poll(() => writes.length).toBe(1);
    expect(writes[0]).toMatchObject({
      expected_updated_at: version,
      whitelist: [
        '192.0.2.2/32',
        '192.0.2.3',
        '192.0.2.4',
        '192.0.2.5',
        '2001:db8::1/128',
        '2001:db8::2',
      ],
    });
    await expect(editor).toBeHidden();
    await expect.poll(reads).toBe(2);
    await page.getByRole('button', { name: '查看详情' }).click();
    const details = page.getByRole('dialog', { name: '规则详情' });
    await expect(details).toContainText('192.0.2.5/32');
    await expect(details).toContainText('2001:db8::2/128');
  });
}

test('a pending invalid entry does not produce a successful partial save', async ({ page }) => {
  const { editor, v4, v6, save, writes, reads } = await openWhitelistEditor(page);
  await v4.fill('192.0.2.6');
  await v6.fill('bad-ip');
  await save.click();
  await expect.poll(() => writes.length).toBe(1);
  expect(writes[0]?.whitelist).toContain('192.0.2.6');
  expect(writes[0]?.whitelist).toContain('bad-ip');
  await expect(editor.getByRole('alert')).toBeVisible();
  await expect(editor).toBeVisible();
  expect(reads()).toBe(1);
});

test('pasting multiple IPv6 entries adds unique removable values', async ({ page }) => {
  const { editor, v6, save, writes } = await openWhitelistEditor(page);
  await v6.focus();
  await v6.evaluate((input) => {
    const clipboard = new DataTransfer();
    clipboard.setData('text/plain', '2001:db8::8,2001:db8::8；2001:db8::9');
    input.dispatchEvent(
      new ClipboardEvent('paste', { clipboardData: clipboard, bubbles: true, cancelable: true }),
    );
  });
  await expect(editor.getByRole('button', { name: '移除 2001:db8::8', exact: true })).toHaveCount(
    1,
  );
  await editor.getByRole('button', { name: '移除 2001:db8::8', exact: true }).click();
  await save.click();
  await expect.poll(() => writes.length).toBe(1);
  expect(writes[0]?.whitelist).toEqual(['192.0.2.2/32', '2001:db8::1/128', '2001:db8::9']);
});
