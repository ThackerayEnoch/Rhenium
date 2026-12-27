import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { nextTick } from 'vue';
import { createMemoryHistory } from 'vue-router';
import { setExternalRedirectForTest } from '@/features/auth/sessionRedirect';
import { createRheniumApp } from './createApp';
import { appError } from './errors';
import { disabledPolicy, fixtureUser, ok, rejected } from './authTestFixtures';

type Mounted = ReturnType<typeof createRheniumApp> & { root: HTMLElement; unmount: () => void };
const openApps = new Set<Mounted>();

const legacyEnabledPolicy = {
  ...disabledPolicy,
  allow_legacy_login: true,
};

function atBase(base: string, path: string) {
  const history = createMemoryHistory(base);
  history.push(path);
  return history;
}

function defaultServer(request: Request): Promise<Response> {
  const path = new URL(request.url).pathname;
  if (path === '/api/users/me' || path === '/api/auth/login')
    return Promise.resolve(ok(fixtureUser));
  if (path === '/api/auth/logout') return Promise.resolve(ok());
  if (path === '/api/auth/registration-policy') return Promise.resolve(ok(legacyEnabledPolicy));
  if (path === '/api/auth/site-info')
    return Promise.resolve(ok({ site_name: null, subtitle: null }));
  if (path === '/api/system/config') return Promise.resolve(ok({}));
  if (path === '/api/system/feature-policy') return Promise.resolve(ok({}));
  if (path === '/api/notices' || path === '/api/problems') {
    return Promise.resolve(ok({ items: [], page: 1, page_size: 10, total: 0 }));
  }
  if (path === '/api/tags') return Promise.resolve(ok([]));
  return Promise.resolve(ok());
}

async function mountAt(
  base: string,
  path: string,
  server: (request: Request) => Promise<Response> = defaultServer,
): Promise<Mounted> {
  vi.stubGlobal('fetch', vi.fn(server));
  const prepared = createRheniumApp(atBase(base, path));
  const root = document.createElement('div');
  document.body.append(root);
  const mounted: Mounted = {
    ...prepared,
    root,
    unmount: () => {
      prepared.app.unmount();
      root.remove();
      openApps.delete(mounted);
    },
  };
  openApps.add(mounted);
  prepared.app.mount(root);
  await prepared.router.isReady();
  await nextTick();
  return mounted;
}

function findButton(root: HTMLElement, label: string) {
  return Array.from(root.querySelectorAll('button')).find((button) =>
    button.textContent?.includes(label),
  );
}

afterEach(() => {
  for (const mounted of openApps) mounted.unmount();
  setExternalRedirectForTest();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  appError.value = false;
});

describe('subpath /home and legacy-login expired-session redirects', () => {
  it.each(['/home', '/home/'])('redirects %s to /app/ when mounted under /app', async (path) => {
    const externalRedirect = vi.fn();
    setExternalRedirectForTest(externalRedirect);

    const { router } = await mountAt('/app/', path);
    expect(router.currentRoute.value.name).toBe('Home');
    expect(router.currentRoute.value.fullPath).toBe('/');
    expect(router.resolve(router.currentRoute.value).href).toBe('/app/');
    expect(externalRedirect).not.toHaveBeenCalled();
  });

  it('redirects /home to / when mounted at root', async () => {
    const externalRedirect = vi.fn();
    setExternalRedirectForTest(externalRedirect);

    const { router } = await mountAt('/', '/home');
    expect(router.currentRoute.value.name).toBe('Home');
    expect(router.currentRoute.value.fullPath).toBe('/');
    expect(externalRedirect).not.toHaveBeenCalled();
  });

  it('redirects to site root / when legacy login fails with 401 under /app', async () => {
    const externalRedirect = vi.fn();
    setExternalRedirectForTest(externalRedirect);

    const { root } = await mountAt('/app/', '/login', async (request) => {
      const path = new URL(request.url).pathname;
      if (path === '/api/users/me' || path === '/api/auth/login/legacy') return rejected();
      return defaultServer(request);
    });

    await vi.waitFor(() => expect(findButton(root, '通过旧系统登录')).toBeDefined());
    findButton(root, '通过旧系统登录')!.click();

    await vi.waitFor(() => expect(externalRedirect).toHaveBeenCalledExactlyOnceWith('/'));
    expect(document.querySelector('.p-toast-summary')?.textContent).toBe(
      '旧系统登录已失效，请先登录旧系统。',
    );
  });

  it.each([
    [403, 'AUTH_ACCOUNT_LOCKED'],
    [503, 'SERVICE_UNAVAILABLE'],
  ])(
    'does not redirect to site root / when legacy login fails with %i under /app',
    async (status, code) => {
      const externalRedirect = vi.fn();
      setExternalRedirectForTest(externalRedirect);

      const { root } = await mountAt('/app/', '/login', async (request) => {
        const path = new URL(request.url).pathname;
        if (path === '/api/users/me') return rejected();
        if (path === '/api/auth/login/legacy') return rejected(status, code);
        return defaultServer(request);
      });

      await vi.waitFor(() => expect(findButton(root, '通过旧系统登录')).toBeDefined());
      findButton(root, '通过旧系统登录')!.click();

      await vi.waitFor(() => expect(document.querySelector('.p-toast-summary')).not.toBeNull());
      expect(externalRedirect).not.toHaveBeenCalled();
    },
  );

  it('does not redirect to site root / when password login fails with 401 under /app', async () => {
    const externalRedirect = vi.fn();
    setExternalRedirectForTest(externalRedirect);

    const { root } = await mountAt('/app/', '/login', async (request) => {
      const path = new URL(request.url).pathname;
      if (path === '/api/users/me') return rejected();
      if (path === '/api/auth/login') return rejected(401, 'AUTH_INVALID_CREDENTIALS');
      return defaultServer(request);
    });

    const username = root.querySelector<HTMLInputElement>('#login-username');
    const password = root.querySelector<HTMLInputElement>('#login-password');
    username!.value = 'alice';
    username!.dispatchEvent(new Event('input', { bubbles: true }));
    password!.value = 'wrong-pass';
    password!.dispatchEvent(new Event('input', { bubbles: true }));
    root
      .querySelector('form')!
      .dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));

    await vi.waitFor(() => expect(document.querySelector('.p-toast-summary')).not.toBeNull());
    expect(externalRedirect).not.toHaveBeenCalled();
  });

  it('does not redirect legacy login 401 to / when mounted at root /', async () => {
    const externalRedirect = vi.fn();
    setExternalRedirectForTest(externalRedirect);

    const { root } = await mountAt('/', '/login', async (request) => {
      const path = new URL(request.url).pathname;
      if (path === '/api/users/me' || path === '/api/auth/login/legacy') return rejected();
      return defaultServer(request);
    });

    await vi.waitFor(() => expect(findButton(root, '通过旧系统登录')).toBeDefined());
    findButton(root, '通过旧系统登录')!.click();

    await vi.waitFor(() =>
      expect(document.querySelector('.p-toast-summary')?.textContent).toBe(
        '旧系统登录已失效，请先登录旧系统。',
      ),
    );
    expect(externalRedirect).not.toHaveBeenCalled();
  });

  it.each([
    ['/', '/app/login'],
    ['/home', '/app/login'],
    ['/problems', '/app/login?redirect=%2Fproblems'],
  ])(
    'redirects unauthenticated cold-start on /app%s to /app/login (not site root /)',
    async (path, expectedHref) => {
      const externalRedirect = vi.fn();
      setExternalRedirectForTest(externalRedirect);

      const { auth, router } = await mountAt('/app/', path, async (request) =>
        new URL(request.url).pathname === '/api/users/me' ? rejected() : defaultServer(request),
      );

      expect(auth.state.status).toBe('anonymous');
      expect(router.currentRoute.value.path).toBe('/login');
      expect(router.resolve(router.currentRoute.value).href).toBe(expectedHref);
      expect(externalRedirect).not.toHaveBeenCalled();
    },
  );

  it('redirects mid-session 401 expiry under /app to /app/login (not site root /)', async () => {
    vi.useFakeTimers();
    const externalRedirect = vi.fn();
    setExternalRedirectForTest(externalRedirect);

    const { auth, router } = await mountAt('/app/', '/problems', async (request) =>
      new URL(request.url).pathname === '/api/auth/keepalive' ? rejected() : defaultServer(request),
    );

    await vi.advanceTimersByTimeAsync(300_000);
    await vi.advanceTimersByTimeAsync(0);

    expect(auth.state.status).toBe('anonymous');
    expect(router.currentRoute.value.path).toBe('/login');
    expect(router.resolve(router.currentRoute.value).href).toBe('/app/login?redirect=%2Fproblems');
    expect(externalRedirect).not.toHaveBeenCalled();
  });

  it('navigates to /app/login (not site root /) on explicit logout', async () => {
    const externalRedirect = vi.fn();
    setExternalRedirectForTest(externalRedirect);

    const { auth, root, router } = await mountAt('/app/', '/problems');
    const logoutButton = findButton(root, '登出');
    expect(logoutButton).toBeDefined();

    logoutButton!.click();
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/login'));

    expect(auth.state.status).toBe('anonymous');
    expect(router.resolve(router.currentRoute.value).href).toBe('/app/login');
    expect(externalRedirect).not.toHaveBeenCalled();
  });
});
