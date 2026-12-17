import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { nextTick } from 'vue';
import { createMemoryHistory } from 'vue-router';
import { createRheniumApp } from './createApp';
import { pageIds } from '@/theme/pages';
import { classicPages } from '@/themes/classic/registry';
import { appError } from './errors';
import type { AuthApi } from '@/features/auth/session';
import { ApiError } from '@/api/errors';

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
});

describe('classic application foundation', () => {
  it('registers one typed classic view for every delivered page id', () => {
    expect(Object.keys(classicPages).sort()).toEqual([...pageIds].sort());
  });

  it('renders the application shell at the root route without mock business data', async () => {
    root = document.createElement('div');
    document.body.append(root);
    mounted = createRheniumApp(createMemoryHistory(), fakeAuthApi());
    mounted.app.mount(root);
    await mounted.router.isReady();

    expect(root.querySelector('h1')?.textContent).toContain('Rhenium 在线评测系统');
    expect(root.textContent).toContain('业务页面尚未迁移');
    expect(root.textContent).not.toContain('A + B Problem');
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
    await mounted.router.push('/forbidden');
    await nextTick();

    expect(root.textContent).toContain('403');
    await mounted.router.push('/not-a-rhenium-route');
    await nextTick();
    expect(root.textContent).toContain('404');
  });
});
