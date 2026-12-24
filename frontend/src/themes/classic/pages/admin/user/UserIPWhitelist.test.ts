import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { createAuthSession } from '@/features/auth/session';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import type { IpStrategy, IpStrategyListItem, IpStrategyWrite } from '@/features/admin/api';
import UserIPWhitelist from './UserIPWhitelist.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});
const version = '2026-01-02T00:00:00Z';
const newer = '2026-01-03T00:00:00Z';
const policy: IpStrategy = {
  updated_at: version,
  ipv4_mode: 'WHITELIST',
  ipv6_mode: 'ALLOW_ALL',
  ip_scope: 'ALL',
  is_enabled: true,
  whitelist: ['192.0.2.1/32'],
  remark: '原始备注',
};
const rows: IpStrategyListItem[] = [1, 2].map((id) => ({
  ...policy,
  updated_at: version,
  user_id: id,
  username: `s000${id}`,
  nickname: `测试昵称 ${id}`,
  ipv4_cidr_count: 1,
  ipv6_cidr_count: 0,
  status: 'enabled',
}));
const scope = ['whitelist:view', 'whitelist:manage'];
let app: App | undefined;
let root: HTMLElement | undefined;
afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});
afterAll(() => vi.unstubAllGlobals());

function ok(data: unknown) {
  return Response.json({ code: 'OK', data });
}

async function mountIp(perms = scope) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: UserIPWhitelist }],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'operator',
    nickname: '操作员',
    password_initialized: true,
    roles: [],
    perms,
  };
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp({ render: () => h(UserIPWhitelist) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  const notify = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);
  return { page, notify };
}

const listPath = '/api/admin/ip-strategies';
const detailPath = '/api/admin/users/1/ip-strategy';
const dialog = () => document.querySelector('[role="dialog"]');

function button(label: string, root: ParentNode = document) {
  const result = root.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
  if (!result) throw new Error(`Missing button ${label}`);
  return result;
}

it('uses one full-width toolbar and eight columns while exposing only read actions to list readers', async () => {
  fetchResponse.mockResolvedValueOnce(ok({ items: rows, total: rows.length }));
  fetchResponse.mockResolvedValueOnce(ok(policy));
  const { page } = await mountIp(['whitelist:view']);
  await vi.waitFor(() => expect(page.textContent).toContain('s0001'));
  expect(page.querySelector('.w-full.min-w-0.p-4')).toBeTruthy();
  expect(page.querySelector('.container')).toBeNull();
  const toolbars = page.querySelectorAll('form[aria-label="IP 规则工具栏"]');
  expect(toolbars).toHaveLength(1);
  expect(toolbars[0]?.classList).toContain('md:flex-nowrap');
  expect(toolbars[0]?.querySelector('.p-inputgroup')?.classList).toContain('sm:w-[19rem]');
  expect(
    toolbars[0]?.querySelector('[role="combobox"]')?.closest('.p-select')?.classList,
  ).toContain('w-28');
  expect([...page.querySelectorAll('th')].map((th) => th.textContent?.trim())).toEqual([
    '学号',
    '昵称',
    'IPv4策略',
    'IPv6策略',
    '登录区域',
    '过期时间',
    '状态',
    '操作',
  ]);
  expect(page.querySelector('button[aria-label="新增IP规则"]')).toBeNull();
  expect(page.querySelector('button[aria-label^="编辑规则"]')).toBeNull();
  expect(page.querySelector('button[aria-label^="切换策略状态"]')).toBeNull();
  button('查看详情 · s0001', page).click();
  await vi.waitFor(() => expect(dialog()?.textContent).toContain('原始备注'));
  const detail = fetchResponse.mock.calls[1]?.[0];
  expect(detail && new URL(detail.url).pathname).toBe(detailPath);
});

it('allows whitelist-manage alone into the batch branch without list or detail requests', async () => {
  const { page } = await mountIp(['whitelist:manage']);
  expect(page.querySelector('form[aria-label="IP 规则工具栏"]')).toBeNull();
  expect(page.textContent).toContain('批量');
  expect(fetchResponse).not.toHaveBeenCalled();
});

it('distinguishes a failed listing from a successful empty listing', async () => {
  fetchResponse.mockResolvedValueOnce(Response.json({ code: 'UNAVAILABLE' }, { status: 503 }));
  fetchResponse.mockResolvedValueOnce(ok({ items: [], total: 0 }));
  const { page } = await mountIp();
  const toolbar = page.querySelector('form[aria-label="IP 规则工具栏"]');
  expect(
    [...(toolbar?.children ?? [])].map(
      (control) =>
        control.getAttribute('aria-label') ??
        control.querySelector('[aria-label]')?.getAttribute('aria-label'),
    ),
  ).toEqual(['IP 规则关键词', '策略状态', '新增IP规则', '刷新']);
  await vi.waitFor(() => expect(page.querySelector('button[aria-label="重试列表"]')).toBeTruthy());
  expect(page.textContent).not.toContain('没有已保存');
  button('重试列表', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('没有已保存'));
});

it('ignores a stale row detail response and uses fresh versions for edit, toggle, and reset', async () => {
  let release: (response: Response) => void = () => {};
  const inFlight = new Promise<Response>((resolve) => {
    release = resolve;
  });
  const requests: string[] = [];
  const writes: IpStrategyWrite[] = [];
  let held = false;
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    requests.push(`${request.method} ${path}`);
    if (request.method === 'PUT') {
      writes.push(await request.json());
      return ok(policy);
    }
    if (path === listPath) return ok({ items: rows, total: rows.length });
    if (path === detailPath && !held) {
      held = true;
      return inFlight;
    }
    return ok({ ...policy, updated_at: newer, remark: '最新备注' });
  });
  const { page } = await mountIp();
  await vi.waitFor(() => expect(page.textContent).toContain('s0002'));
  button('查看详情 · s0001', page).click();
  button('查看详情 · s0002', page).click();
  await vi.waitFor(() => {
    expect(dialog()?.textContent).toContain('s0002');
    expect(dialog()?.textContent).toContain('最新备注');
  });
  release(ok(policy));
  await vi.waitFor(() => expect(dialog()?.textContent).not.toContain('原始备注'));
  button('关闭').click();
  await vi.waitFor(() => expect(dialog()).toBeNull());

  for (const [label, action] of [
    ['编辑规则', '保存'],
    ['切换策略状态', '确认'],
    ['重置为放行', '确认'],
  ] as const) {
    const control = button(`${label} · s0001`, page);
    control.click();
    if (label === '切换策略状态') expect(control.getAttribute('aria-pressed')).toBe('true');
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('s0001'));
    expect(requests.at(-1)).toBe(`GET ${detailPath}`);
    button(action).click();
    await vi.waitFor(() => expect(dialog()).toBeNull());
  }
  expect(writes).toHaveLength(3);
  expect(writes.every((body) => body.expected_updated_at === newer && !body.create_only)).toBe(
    true,
  );
  expect(writes[1]?.is_enabled).toBe(false);
  expect(writes[2]).toMatchObject({
    ipv4_mode: 'ALLOW_ALL',
    ipv6_mode: 'ALLOW_ALL',
    ip_scope: 'ALL',
    is_enabled: false,
  });
  expect(requests.every((entry) => !entry.startsWith('DELETE'))).toBe(true);
});

it.each([true, false])(
  'reloads a conflicting save before allowing the operator to confirm again (create-only: %s)',
  async (createOnly) => {
    const writes: IpStrategyWrite[] = [];
    let reads = 0;
    fetchResponse.mockImplementation(async (request) => {
      const path = new URL(request.url).pathname;
      if (path === listPath) return ok({ items: rows, total: rows.length });
      if (request.method === 'PUT') {
        writes.push(await request.json());
        return writes.length === 1
          ? Response.json({ code: 'IP_STRATEGY_VERSION_CONFLICT' }, { status: 409 })
          : ok(policy);
      }
      if (++reads > 1) return ok({ ...policy, updated_at: newer, remark: '并发修改的备注' });
      return ok({ ...policy, updated_at: createOnly ? null : version });
    });
    const { page, notify } = await mountIp();
    if (createOnly) {
      button('新增IP规则', page).click();
      const input = await vi.waitFor(() => {
        const control = dialog()?.querySelector<HTMLInputElement>('#ip-strategy-target');
        if (!control) throw new Error('Missing user ID input');
        return control;
      });
      input.value = '1';
      input.dispatchEvent(new Event('input'));
      button('查询用户').click();
    } else {
      await vi.waitFor(() => expect(page.textContent).toContain('s0001'));
      button('编辑规则 · s0001', page).click();
    }
    await vi.waitFor(() => expect(button('保存').disabled).toBe(false));
    button('保存').click();
    await vi.waitFor(() =>
      expect(dialog()?.querySelector<HTMLInputElement>('label input')?.value).toBe(
        '并发修改的备注',
      ),
    );
    expect(notify).toHaveBeenCalledWith(expect.objectContaining({ severity: 'warn' }));
    expect(writes).toHaveLength(1);
    expect(writes[0]).toMatchObject(
      createOnly ? { create_only: true } : { expected_updated_at: version },
    );
    await vi.waitFor(() => expect(button('保存').disabled).toBe(false));
    button('保存').click();
    await vi.waitFor(() => expect(writes).toHaveLength(2));
    expect(writes[1]).toMatchObject({ expected_updated_at: newer, remark: '并发修改的备注' });
    expect(writes[1]?.create_only).toBeUndefined();
  },
);
