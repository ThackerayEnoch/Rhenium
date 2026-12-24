import { afterEach, expect, it, vi } from 'vite-plus/test';
import { h, nextTick } from 'vue';
import { useApiClient } from '@/api/client';
import * as apiErrors from '@/api/errors';
import { listRoles } from '@/features/admin/api';
import { useAdminQuery } from '@/features/admin/requests';
import { usePublicProfile } from '@/features/portal/profile';
import { getPublicProfile } from '@/features/portal/api';
import { createRheniumApp } from './createApp';
import { appError } from './errors';
import { at, deferred, disabledPolicy, fixtureUser, ok, rejected } from './authTestFixtures';

type Mounted = ReturnType<typeof createRheniumApp> & { root: HTMLElement; unmount: () => void };
const openApps = new Set<Mounted>();

afterEach(() => {
  for (const mounted of openApps) mounted.unmount();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  appError.value = false;
});

function prepare(path: string, server: (request: Request) => Promise<Response>) {
  vi.stubGlobal('fetch', server);
  return createRheniumApp(at(path));
}

async function mount(prepared: ReturnType<typeof createRheniumApp>): Promise<Mounted> {
  const root = document.createElement('div');
  document.body.append(root);
  const mounted = {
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
  return mounted;
}

function fixture(request: Request) {
  const path = new URL(request.url).pathname;
  if (path === '/api/users/me' || path === '/api/auth/login') return ok(fixtureUser);
  if (path === '/api/auth/registration-policy') return ok(disabledPolicy);
  if (path === '/api/system/config') return ok({});
  if (path === '/api/notices' || path === '/api/problems')
    return ok({ items: [], page: 1, page_size: 10, total: 0 });
  if (path === '/api/tags') return ok([]);
  return ok();
}

function observeApiErrors() {
  const observed: apiErrors.ApiError[] = [];
  const productionUnwrap = apiErrors.unwrap;
  vi.spyOn(apiErrors, 'unwrap').mockImplementation(
    <T>(result: Parameters<typeof productionUnwrap<T>>[0]) => {
      try {
        return productionUnwrap(result);
      } catch (reason) {
        if (reason instanceof apiErrors.ApiError) observed.push(reason);
        throw reason;
      }
    },
  );
  return observed;
}

const toastMessages = () =>
  Array.from(document.querySelectorAll('.p-toast-summary'), (element) => element.textContent);

it('consumes late admin and profile 401s after keepalive expires the active generation', async () => {
  const admin = deferred<Response>();
  const profile = deferred<Response>();
  const keepalive = deferred<Response>();
  const navigation = deferred<void>();
  const observed = observeApiErrors();
  const server = vi.fn(async (request: Request) => {
    switch (new URL(request.url).pathname) {
      case '/api/admin/roles':
        return admin.promise;
      case '/api/users/99':
        return profile.promise;
      case '/api/users/100':
        return rejected();
      case '/api/auth/keepalive':
        return keepalive.promise;
      default:
        return fixture(request);
    }
  });

  vi.useFakeTimers();
  const prepared = prepare('/', server);
  prepared.router.addRoute({
    path: '/test-private/:userId',
    name: 'auth-guard-fixture',
    meta: {
      requiresAuth: true,
      authLayout: true,
      pageId: 'User',
      guestOnly: false,
      portalLayout: false,
    },
    component: {
      setup() {
        const client = useApiClient();
        const query = useAdminQuery(() => listRoles(client));
        const user = usePublicProfile();
        void query.load();
        return () =>
          h(
            'output',
            [query.loading.value, user.loading.value, query.error.value, user.failed.value].join(
              '|',
            ),
          );
      },
    },
  });
  prepared.router.beforeEach(async (to) => {
    if (to.name === 'Login') await navigation.promise;
  });
  await prepared.router.push({ name: 'auth-guard-fixture', params: { userId: '99' } });
  const { auth, root, router } = await mount(prepared);
  const replace = vi.spyOn(router, 'replace');
  await vi.advanceTimersByTimeAsync(0);
  expect(root.querySelector('output')?.textContent ?? root.textContent).toBe('true|true||false');
  const generation = auth.generation();

  await vi.advanceTimersByTimeAsync(300_000);
  expect(server.mock.calls.some(([request]) => request.url.endsWith('/api/auth/keepalive'))).toBe(
    true,
  );
  keepalive.resolve(rejected());
  await vi.advanceTimersByTimeAsync(0);
  expect(auth.state.status).toBe('anonymous');
  expect(auth.generation()).toBeGreaterThan(generation);
  expect(replace).toHaveBeenCalledExactlyOnceWith({
    path: '/login',
    query: { redirect: '/test-private/99' },
  });

  admin.resolve(rejected());
  profile.resolve(rejected());
  await vi.advanceTimersByTimeAsync(0);
  expect(root.querySelector('output')?.textContent).toBe('false|false||false');
  expect(observed.map(({ authHandled }) => authHandled)).toEqual([true, true, true]);
  expect(toastMessages()).toEqual(['登录状态已失效，请重新登录']);
  expect(replace).toHaveBeenCalledTimes(1);
  await expect(getPublicProfile(100, prepared.client)).rejects.toMatchObject({ authHandled: true });
  expect(replace).toHaveBeenCalledTimes(1);
  navigation.resolve();
  await replace.mock.results[0]?.value;
  expect(router.currentRoute.value.fullPath).toBe('/login?redirect=%2Ftest-private%2F99');
});

it('consumes a delayed 401 following re-login without changing state or notifying', async () => {
  const oldResponse = deferred<Response>();
  const { auth, client, router } = await mount(
    prepare('/problems', async (request) =>
      request.url.endsWith('/api/users/99') ? oldResponse.promise : fixture(request),
    ),
  );
  const replace = vi.spyOn(router, 'replace');
  const read = getPublicProfile(99, client);
  const consumed = expect(read).rejects.toMatchObject({ status: 401, authHandled: true });
  await auth.login({ username: 'judge_user', password: 'secret' });
  const generation = auth.generation();
  oldResponse.resolve(rejected());
  await consumed;
  expect(auth.generation()).toBe(generation);
  expect(auth.state.user?.id).toBe(fixtureUser.id);
  expect(auth.state.status).toBe('authenticated');
  expect(replace).not.toHaveBeenCalled();
  expect(toastMessages()).toEqual([]);
});

it.each(['re-login', 'unmount'])(
  'consumes a stale 403 when %s occurs during clone JSON',
  async (interrupt) => {
    const body = deferred<unknown>();
    const started = deferred<void>();
    const response = rejected(403, 'AUTH_FIRST_PASSWORD_REQUIRED');
    const clone = response.clone();
    vi.spyOn(clone, 'json').mockImplementation(() => {
      started.resolve();
      return body.promise;
    });
    vi.spyOn(response, 'clone').mockReturnValue(clone);

    const mounted = await mount(
      prepare('/problems', async (request) =>
        request.url.endsWith('/api/users/99') ? response : fixture(request),
      ),
    );
    const { auth, router, client } = mounted;
    const replace = vi.spyOn(router, 'replace');
    const addToast = vi.spyOn(mounted.app.config.globalProperties.$toast, 'add');
    const read = getPublicProfile(99, client);
    const consumed = expect(read).rejects.toMatchObject({ status: 403, authHandled: true });
    await started.promise;
    if (interrupt === 're-login') await auth.login({ username: 'judge_user', password: 'secret' });
    else mounted.unmount();
    const generation = auth.generation();
    body.resolve({ code: 'AUTH_FIRST_PASSWORD_REQUIRED' });
    await consumed;
    expect(auth.generation()).toBe(generation);
    expect(auth.state.user?.id).toBe(fixtureUser.id);
    expect(auth.state.status).toBe('authenticated');
    expect(replace).not.toHaveBeenCalled();
    expect(addToast).not.toHaveBeenCalled();
    expect(toastMessages()).toEqual([]);
  },
);

it('consumes a 401 arriving after the app unmounts', async () => {
  const response = deferred<Response>();
  const mounted = await mount(
    prepare('/problems', async (request) =>
      request.url.endsWith('/api/users/99') ? response.promise : fixture(request),
    ),
  );
  const replace = vi.spyOn(mounted.router, 'replace');
  const read = getPublicProfile(99, mounted.client);
  const consumed = expect(read).rejects.toMatchObject({ status: 401, authHandled: true });
  mounted.unmount();
  response.resolve(rejected());
  await consumed;
  expect(mounted.auth.state.status).toBe('authenticated');
  expect(replace).not.toHaveBeenCalled();
});

it('redirects once after simultaneous active first-password responses', async () => {
  const server = async (request: Request) =>
    request.url.endsWith('/api/users/99')
      ? rejected(403, 'AUTH_FIRST_PASSWORD_REQUIRED')
      : fixture(request);
  const { auth, client, router } = await mount(prepare('/problems', server));
  const replace = vi.spyOn(router, 'replace');
  const settled = await Promise.allSettled([
    getPublicProfile(99, client),
    getPublicProfile(99, client),
  ]);
  expect(settled).toEqual(
    Array.from({ length: 2 }, () => ({
      status: 'rejected',
      reason: expect.objectContaining({ authHandled: true }),
    })),
  );
  expect(auth.state.status).toBe('first-password');
  await replace.mock.results[0]?.value;
  expect(router.currentRoute.value.name).toBe('ChangePassword');
  expect(router.currentRoute.value.query.redirect).toBe('/problems');
  expect(replace).toHaveBeenCalledTimes(1);
  expect(toastMessages()).toEqual([]);
});

it('isolates real profile requests, router state and toasts between mounted apps', async () => {
  const aProfile = deferred<Response>();
  const a = await mount(
    prepare('/users/99', async (request) =>
      request.url.endsWith('/api/users/99') ? aProfile.promise : fixture(request),
    ),
  );
  const b = await mount(
    prepare('/users/99', async (request) =>
      request.url.endsWith('/api/users/99')
        ? ok({ ...fixtureUser, id: 99, nickname: '另一个应用' })
        : fixture(request),
    ),
  );
  await vi.waitFor(() => expect(b.root.textContent).toContain('另一个应用'));
  const bGeneration = b.auth.generation();
  const bReplace = vi.spyOn(b.router, 'replace');
  aProfile.resolve(rejected());
  await vi.waitFor(() => expect(a.router.currentRoute.value.name).toBe('Login'));
  expect(a.auth.state.status).toBe('anonymous');
  expect(b.auth.state.status).toBe('authenticated');
  expect(b.auth.generation()).toBe(bGeneration);
  expect(b.router.currentRoute.value.path).toBe('/users/99');
  expect(bReplace).not.toHaveBeenCalled();
  expect(b.root.textContent).toContain('另一个应用');
  expect(toastMessages()).toEqual(['登录状态已失效，请重新登录']);
});

it('lets the cold-start probe preserve the original deep-link without an expiry toast', async () => {
  const observed = observeApiErrors();
  const prepared = prepare('/problems/1001', async (request) =>
    request.url.endsWith('/api/users/me') ? rejected() : fixture(request),
  );
  const replace = vi.spyOn(prepared.router, 'replace');
  const { router, auth } = await mount(prepared);
  await nextTick();
  expect(auth.state.status).toBe('anonymous');
  expect(router.currentRoute.value.query.redirect).toBe('/problems/1001');
  expect(router.currentRoute.value.fullPath).toBe('/login?redirect=%2Fproblems%2F1001');
  expect(replace).not.toHaveBeenCalled();
  expect(observed.map(({ authHandled }) => authHandled)).toEqual([false]);
  expect(toastMessages()).toEqual([]);
});

it('keeps one five-minute request in flight, catches up on visibility, and stops on logout or unmount', async () => {
  const waiting = deferred<Response>();
  const keepalive = vi
    .fn<() => Promise<Response>>()
    .mockReturnValueOnce(waiting.promise)
    .mockResolvedValueOnce(rejected(503, 'SERVICE_UNAVAILABLE'))
    .mockRejectedValueOnce(new TypeError('offline'))
    .mockImplementation(async () => ok('alive'));
  vi.useFakeTimers();
  const mounted = await mount(
    prepare('/problems', async (request) =>
      request.url.endsWith('/api/auth/keepalive') ? keepalive() : fixture(request),
    ),
  );
  const replace = vi.spyOn(mounted.router, 'replace');
  await vi.advanceTimersByTimeAsync(299_999);
  expect(keepalive).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  expect(keepalive).toHaveBeenCalledTimes(1);
  vi.setSystemTime(Date.now() + 300_000);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(keepalive).toHaveBeenCalledTimes(1);
  waiting.resolve(ok('alive'));
  await vi.advanceTimersByTimeAsync(0);
  expect(toastMessages()).toEqual([]);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(keepalive).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(300_000);
  expect(keepalive).toHaveBeenCalledTimes(2);
  expect(toastMessages()).toEqual([]);
  await vi.advanceTimersByTimeAsync(300_000);
  expect(keepalive).toHaveBeenCalledTimes(3);
  expect(toastMessages()).toEqual([]);
  expect(mounted.auth.state.status).toBe('authenticated');
  expect(replace).not.toHaveBeenCalled();

  await mounted.auth.logout();
  await vi.advanceTimersByTimeAsync(600_000);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(keepalive).toHaveBeenCalledTimes(3);
  await mounted.auth.login({ username: 'judge_user', password: 'secret' });
  mounted.unmount();
  await vi.advanceTimersByTimeAsync(600_000);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(keepalive).toHaveBeenCalledTimes(3);
});

it('reschedules the remaining 20ms when a wake follows a jittered keepalive', async () => {
  vi.useFakeTimers();
  vi.setSystemTime(0);
  const fakeNow = Date.now;
  let clockOffset = 0;
  vi.spyOn(Date, 'now').mockImplementation(() => fakeNow() + clockOffset);
  const attempts: number[] = [];
  await mount(
    prepare('/problems', async (request) => {
      if (!request.url.endsWith('/api/auth/keepalive')) return fixture(request);
      attempts.push(Date.now());
      return ok('alive');
    }),
  );

  await vi.advanceTimersByTimeAsync(299_999);
  clockOffset = 20;
  await vi.advanceTimersByTimeAsync(1);
  expect(attempts).toEqual([300_020]);
  clockOffset = 0;
  await vi.advanceTimersByTimeAsync(300_000);
  expect(attempts).toEqual([300_020]);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(19);
  expect(attempts).toEqual([300_020]);
  await vi.advanceTimersByTimeAsync(1);
  expect(attempts).toEqual([300_020, 600_020]);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(attempts).toEqual([300_020, 600_020]);
});

it('catches up after a non-integral visibility wake and schedules from completion', async () => {
  vi.useFakeTimers();
  vi.setSystemTime(0);
  const reply = deferred<Response>();
  const keepalive = vi.fn(async () => ok('alive')).mockReturnValueOnce(reply.promise);
  await mount(
    prepare('/problems', async (request) =>
      request.url.endsWith('/api/auth/keepalive') ? keepalive() : fixture(request),
    ),
  );

  await vi.advanceTimersByTimeAsync(135_791);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(keepalive).not.toHaveBeenCalled();
  vi.setSystemTime(300_137);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(keepalive).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(74);
  reply.resolve(ok('alive'));
  await vi.advanceTimersByTimeAsync(0);
  await vi.advanceTimersByTimeAsync(299_999);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(keepalive).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(Date.now()).toBe(600_211);
  expect(keepalive).toHaveBeenCalledTimes(2);
});

it.each(['401', 'network rejection'])(
  'keeps the re-login cycle independent of a hanging keepalive that ends with %s',
  async (outcome) => {
    vi.useFakeTimers();
    const releaseOld = deferred<void>();
    const activeReply = deferred<Response>();
    const keepalive = vi
      .fn(async () => ok('alive'))
      .mockImplementationOnce(async () => {
        await releaseOld.promise;
        if (outcome === 'network rejection') throw new TypeError('offline');
        return rejected();
      })
      .mockReturnValueOnce(activeReply.promise);
    const { auth, router } = await mount(
      prepare('/problems', async (request) =>
        request.url.endsWith('/api/auth/keepalive') ? keepalive() : fixture(request),
      ),
    );
    const replace = vi.spyOn(router, 'replace');
    await vi.advanceTimersByTimeAsync(300_000);
    expect(keepalive).toHaveBeenCalledTimes(1);
    await auth.logout();
    await auth.login({ username: 'judge_user', password: 'secret' });
    const generation = auth.generation();
    await vi.advanceTimersByTimeAsync(299_999);
    expect(keepalive).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(keepalive).toHaveBeenCalledTimes(2);

    releaseOld.resolve();
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(300_017);
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(0);
    expect(keepalive).toHaveBeenCalledTimes(2);
    expect(auth.generation()).toBe(generation);
    expect(auth.state.status).toBe('authenticated');
    expect(replace).not.toHaveBeenCalled();
    expect(toastMessages()).toEqual([]);

    activeReply.resolve(ok('alive'));
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(299_999);
    expect(keepalive).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(keepalive).toHaveBeenCalledTimes(3);
  },
);
