import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ConfirmationService from 'primevue/confirmationservice';
import ToastService from 'primevue/toastservice';
import { createAuthSession } from '@/features/auth/session';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import OnlineUsers from './OnlineUsers.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});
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

async function mountOnline(perms = ['online:view', 'online:delete']) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: OnlineUsers }],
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
  app = createApp({ render: () => h(OnlineUsers) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .use(ConfirmationService)
    .provide(authSessionKey, auth);
  const notify = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);
  return { page, notify };
}

const online = {
  total: 73,
  online_admin_count: 19,
  token_ttl_secs: 3600,
  page: 1,
  page_size: 10,
  total_pages: 8,
};
const items = [0, 100, 500, 3600, 9900].map((ttl_secs, index) => ({
  user_id: index + 20,
  username: `fixture_${index}`,
  nickname: `合成昵称 ${index}`,
  ttl_secs,
  roles: ['user'],
  login_ip: '198.51.100.4',
}));

it('shows global counts, nicknames and clamped red, orange and green progress bars', async () => {
  fetchResponse.mockResolvedValueOnce(ok({ ...online, items }));
  const { page } = await mountOnline();
  await vi.waitFor(() => expect(page.textContent).toContain('合成昵称 4'));
  expect(page.textContent).toMatch(/当前在线人数\s*73/);
  expect(page.textContent).toMatch(/在线管理员\s*19/);
  const bars = [...page.querySelectorAll('[role="progressbar"]')];
  expect(bars.map((bar) => bar.getAttribute('aria-valuenow'))).toEqual([
    '0',
    '3',
    '14',
    '100',
    '100',
  ]);
  expect(bars.map((bar) => bar.querySelector('[data-pc-section="value"]')?.className)).toEqual([
    expect.stringContaining('bg-red-500'),
    expect.stringContaining('bg-red-500'),
    expect.stringContaining('bg-orange-500'),
    expect.stringContaining('bg-green-500'),
    expect.stringContaining('bg-green-500'),
  ]);
});

it('shows only retry after a failure and an empty message after a successful retry', async () => {
  fetchResponse.mockResolvedValueOnce(Response.json({ code: 'UNAVAILABLE' }, { status: 503 }));
  fetchResponse.mockResolvedValueOnce(
    ok({ ...online, total: 0, online_admin_count: 0, items: [] }),
  );
  const { page, notify } = await mountOnline(['online:view']);
  const retry = await vi.waitFor(() => {
    const button = page.querySelector<HTMLButtonElement>('button[aria-label="重试"]');
    if (!button) throw new Error('Missing retry');
    return button;
  });
  expect(page.textContent).not.toContain('暂无在线用户');
  expect(notify).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error' }));
  retry.click();
  await vi.waitFor(() => expect(page.textContent).toContain('暂无在线用户'));
});

it('requires confirmation before revoking a session', async () => {
  fetchResponse.mockResolvedValueOnce(ok({ ...online, items }));
  fetchResponse.mockResolvedValueOnce(ok(null));
  fetchResponse.mockResolvedValueOnce(ok({ ...online, items: items.slice(1) }));
  const { page } = await mountOnline();
  await vi.waitFor(() => expect(page.textContent).toContain('合成昵称 0'));
  page.querySelector<HTMLButtonElement>('button[aria-label="下线用户"]')?.click();
  expect(fetchResponse).toHaveBeenCalledTimes(1);
  await vi.waitFor(() => {
    expect(document.querySelector('[role="alertdialog"]')?.textContent).toContain('fixture_0');
  });
  document.querySelector<HTMLButtonElement>('button[aria-label="确认下线"]')?.click();
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(3));
  const request = fetchResponse.mock.calls[1]?.[0];
  expect(request?.method).toBe('DELETE');
  expect(request && new URL(request.url).pathname).toBe('/api/admin/online-users/20');
});
