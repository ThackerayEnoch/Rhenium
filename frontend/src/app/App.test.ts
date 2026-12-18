import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { nextTick } from 'vue';
import { createMemoryHistory } from 'vue-router';
import { createRheniumApp } from './createApp';
import { pageIds } from '@/theme/pages';
import { classicPages } from '@/themes/classic/registry';
import { appError } from './errors';
import type { AuthApi } from '@/features/auth/session';
import { ApiError } from '@/api/errors';

vi.mock('@/features/portal/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/features/portal/api')>()),
  listNotices: vi.fn(async () => ({ items: [], page: 1, page_size: 5, total: 0 })),
}));

let mounted: ReturnType<typeof createRheniumApp> | undefined;
let root: HTMLDivElement | undefined;

function fakeAuthApi(overrides: Partial<AuthApi> = {}): AuthApi {
  return {
    getCurrentUser: vi.fn(async () => {
      throw new ApiError(401, 'AUTH_UNAUTHORIZED');
    }),
    login: vi.fn(async () => ({
      id: 1,
      username: 'alice',
      nickname: 'Alice',
      password_initialized: true,
      roles: [],
      perms: [],
    })),
    register: vi.fn(async () => undefined),
    logout: vi.fn(async () => undefined),
    firstPassword: vi.fn(async () => undefined),
    changePassword: vi.fn(async () => undefined),
    ...overrides,
  };
}

afterEach(() => {
  appError.value = false;
  mounted?.app.unmount();
  root?.remove();
  mounted = undefined;
  root = undefined;
  vi.restoreAllMocks();
});

describe('classic application foundation', () => {
  it('registers one typed classic view for every delivered page id', () => {
    expect(Object.keys(classicPages).sort()).toEqual([...pageIds].sort());
  });

  it('redirects an anonymous visitor from the root to login without a return path', async () => {
    root = document.createElement('div');
    document.body.append(root);
    mounted = createRheniumApp(createMemoryHistory(), fakeAuthApi());
    mounted.app.mount(root);
    await mounted.router.isReady();

    expect(mounted.router.currentRoute.value.fullPath).toBe('/login');
  });

  it('renders the legacy portal structure at the root after login', async () => {
    vi.spyOn(globalThis, 'fetch').mockResolvedValue(
      new Response(
        JSON.stringify({
          code: 'OK',
          message: 'success',
          trace_id: 'test',
          data: { items: [], page: 1, page_size: 5, total: 0 },
        }),
        { headers: { 'Content-Type': 'application/json' } },
      ),
    );
    root = document.createElement('div');
    document.body.append(root);
    mounted = createRheniumApp(createMemoryHistory(), fakeAuthApi());
    mounted.app.mount(root);
    await mounted.router.isReady();
    await mounted.auth.login({ username: 'alice', password: 'secret' });
    await mounted.router.push('/');
    await vi.waitFor(() => expect(root?.textContent).toContain('暂无公告'));

    expect(root.querySelector('h2')?.textContent).toContain('系统公告');
    expect(root.querySelector('img[alt="济南大学在线测评系统"]')).not.toBeNull();
    expect(root.textContent).toContain('暂无公告');
    expect(root.textContent).not.toContain('业务页面尚未迁移');
  });

  it('guards private routes for guests and permits them after login', async () => {
    root = document.createElement('div');
    document.body.append(root);
    mounted = createRheniumApp(createMemoryHistory(), fakeAuthApi());
    mounted.app.mount(root);
    await mounted.router.isReady();
    await mounted.router.push('/change-password');
    await nextTick();
    expect(mounted.router.currentRoute.value.path).toBe('/login');
    expect(mounted.router.currentRoute.value.query.redirect).toBe('/change-password');

    await mounted.auth.login({ username: 'alice', password: 'secret' });
    await mounted.router.push('/change-password');
    await nextTick();
    expect(mounted.router.currentRoute.value.path).toBe('/change-password');
  });

  it('renders the forbidden and catch-all routes as distinct states', async () => {
    root = document.createElement('div');
    document.body.append(root);
    mounted = createRheniumApp(createMemoryHistory(), fakeAuthApi());
    mounted.app.mount(root);
    await mounted.router.isReady();
    await mounted.auth.login({ username: 'alice', password: 'secret' });
    await mounted.router.push('/forbidden');
    await nextTick();

    expect(root.textContent).toContain('403');
    await mounted.router.push('/not-a-rhenium-route');
    await nextTick();
    expect(root.textContent).toContain('404');
  });
});
