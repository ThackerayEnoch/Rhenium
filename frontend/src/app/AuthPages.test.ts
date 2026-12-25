import { afterEach, expect, it, vi } from 'vite-plus/test';
import { nextTick } from 'vue';
import { createRheniumApp } from './createApp';
import { appError } from './errors';
import { at, deferred, disabledPolicy, fixtureUser, ok, rejected } from './authTestFixtures';

const enabledPolicy = { ...disabledPolicy, allow_register: true, allow_legacy_login: true };
const authRoots: { root: HTMLElement; app: ReturnType<typeof createRheniumApp>['app'] }[] = [];

afterEach(() => {
  for (const { app, root } of authRoots.splice(0)) {
    app.unmount();
    root.remove();
  }
  appError.value = false;
  vi.unstubAllGlobals();
});

function common(path: string) {
  if (path === '/api/auth/registration-policy') return ok(disabledPolicy);
  if (path === '/api/auth/site-info') return ok({ site_name: null, subtitle: null });
  if (path === '/api/system/config') return ok({});
  if (path === '/api/notices') return ok({ items: [], page: 1, page_size: 10, total: 0 });
  if (path === '/api/users/42') return ok(fixtureUser);
  return ok();
}

async function start(path: string, api: (path: string, request: Request) => Promise<Response>) {
  const fetch = vi.fn((request: Request) => api(new URL(request.url).pathname, request));
  vi.stubGlobal('fetch', fetch);
  const app = createRheniumApp(at(path));
  const root = document.createElement('div');
  document.body.append(root);
  authRoots.push({ root, app: app.app });
  app.app.mount(root);
  await app.router.isReady();
  await nextTick();
  return { ...app, root, fetch };
}

const button = (root: ParentNode, label: string) =>
  Array.from(root.querySelectorAll('button')).find((node) => node.textContent?.trim() === label);

function type(root: ParentNode, id: string, value: string) {
  const input = root.querySelector<HTMLInputElement>(`#${id}`);
  if (!input) throw new Error(`Missing input ${id}`);
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

function click(root: ParentNode, label: string) {
  const control = button(root, label);
  if (!control) throw new Error(`Missing button ${label}`);
  control.click();
}

const passwordTitle = 'Rhenium 账户密码修改';

it.each(['pending-to-enabled', 'failed', 'disabled'])(
  'gates login buttons and help copy for policy %s',
  async (policy) => {
    const waiting = deferred<Response>();
    const { root } = await start('/login', async (path) => {
      if (path === '/api/users/me') return rejected();
      if (path !== '/api/auth/registration-policy') return common(path);
      return waiting.promise;
    });
    await vi.waitFor(() => expect(button(root, '登录')).toBeDefined());
    expect(button(root, '注册新账户')).toBeUndefined();
    expect(button(root, '通过旧系统登录')).toBeUndefined();

    waiting.resolve(
      policy === 'disabled'
        ? ok(disabledPolicy)
        : policy === 'failed'
          ? rejected(503, 'SERVICE_UNAVAILABLE')
          : ok(enabledPolicy),
    );
    await vi.waitFor(() => {
      const assert = (name: string) =>
        expect(Boolean(button(root, name))).toBe(policy === 'pending-to-enabled');
      assert('注册新账户');
      assert('通过旧系统登录');
    });

    root.querySelector<HTMLElement>('[aria-label="登录说明"]')?.click();
    await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).not.toBeNull());
    const text = document.querySelector('[role="dialog"]')?.textContent ?? '';
    expect(text.includes('「注册新账户」')).toBe(policy === 'pending-to-enabled');
    expect(text.includes('「通过旧系统登录」')).toBe(policy === 'pending-to-enabled');
  },
);

it('renders closed registration guidance with no submission form', async () => {
  const { root, router } = await start('/register', async (path) =>
    path === '/api/users/me' ? rejected() : common(path),
  );
  await vi.waitFor(() => expect(root.textContent).toContain('当前暂不开放注册。'));
  expect(root.querySelector('form')).toBeNull();
  click(root, '返回登录');
  await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('Login'));
});

it.each(['normal', 'legacy'])(
  'handles uninitialized %s login, validates both fields and returns to the redirect',
  async (method) => {
    let loggedIn = false;
    const user = { ...fixtureUser, password_initialized: false };
    const { root, router, auth, fetch } = await start(
      '/login?redirect=%2Franking',
      async (path) => {
        if (path === '/api/users/me') return loggedIn ? ok(user) : rejected();
        if (path === '/api/auth/registration-policy') return ok(enabledPolicy);
        if (path === '/api/auth/site-info') return ok({ site_name: null, subtitle: null });
        if (path === '/api/auth/login/legacy' || path === '/api/auth/login') {
          loggedIn = true;
          return ok(user);
        }
        if (path === '/api/users/me/password/first') return ok();
        if (path === '/api/users/rank') return ok({ items: [], page: 1, page_size: 10, total: 0 });
        return common(path);
      },
    );

    if (method === 'legacy') {
      await vi.waitFor(() => expect(button(root, '通过旧系统登录')).toBeDefined());
      click(root, '通过旧系统登录');
    } else {
      type(root, 'login-username', 'judge_user');
      type(root, 'login-password', 'Password123');
      click(root, '登录');
    }

    await vi.waitFor(() => expect(root.textContent).toContain(passwordTitle));
    expect(router.currentRoute.value.fullPath).toBe('/change-password?redirect=%2Franking');
    expect(auth.state.status).toBe('authenticated');
    expect(root.querySelectorAll('form input')).toHaveLength(2);
    expect(button(root, '退出登录')).toBeUndefined();

    const loginPath = method === 'legacy' ? '/api/auth/login/legacy' : '/api/auth/login';
    const login = fetch.mock.calls.find(
      ([request]) => new URL(request.url).pathname === loginPath,
    )?.[0];
    expect(login?.method).toBe('POST');
    expect(login?.credentials).toBe('include');
    expect(await login?.json()).toEqual(
      method === 'legacy' ? {} : { username: 'judge_user', password: 'Password123' },
    );

    type(root, 'new-password', 'bad');
    type(root, 'confirm-new-password', 'wrong');
    click(root, '修改密码');
    await nextTick();
    expect(root.querySelector('#new-password-error.text-red-500')?.textContent).toContain('8–64');
    expect(root.querySelector('#confirm-password-error.text-red-500')?.textContent).toContain(
      '不一致',
    );
    type(root, 'new-password', 'Abc1234 ');
    type(root, 'confirm-new-password', 'Abc1234 ');
    click(root, '修改密码');
    await nextTick();
    expect(root.querySelector('#new-password-error')?.textContent).toContain('不含空格');
    expect(fetch.mock.calls.some(([request]) => request.url.endsWith('/password/first'))).toBe(
      false,
    );

    type(root, 'new-password', 'Rhenium123');
    type(root, 'confirm-new-password', 'Rhenium123');
    click(root, '修改密码');
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/ranking'));
    expect(auth.state.status).toBe('authenticated');
    expect(auth.state.user?.password_initialized).toBe(true);
    expect(document.querySelector('.p-toast-summary')?.textContent).toBe('密码修改成功！');
    const change = fetch.mock.calls.find(([request]) =>
      request.url.endsWith('/password/first'),
    )?.[0];
    expect(await change?.json()).toEqual({ new_password: 'Rhenium123' });
  },
);

it.each(['/change-password', '/app/auth/password', '/auth/password'])(
  'redirects initialized users from %s to profile security',
  async (path) => {
    const { router } = await start(path, async (url) =>
      url === '/api/users/me' ? ok(fixtureUser) : common(url),
    );
    expect(router.currentRoute.value.fullPath).toBe('/users/42?tab=security');
  },
);

it.each(['logout', 'submit'])(
  'lets a restricted session %s from the legacy password route',
  async (action) => {
    const { root, auth, router, fetch } = await start('/app/auth/password', async (path) =>
      path === '/api/users/me' ? rejected(403, 'AUTH_FIRST_PASSWORD_REQUIRED') : common(path),
    );
    await vi.waitFor(() => expect(root.textContent).toContain(passwordTitle));
    expect(router.currentRoute.value.path).toBe('/change-password');
    expect(auth.state.status).toBe('first-password');
    expect(root.querySelectorAll('form input')).toHaveLength(2);
    expect(button(root, '退出登录')).toBeDefined();
    if (action === 'submit') {
      type(root, 'new-password', 'Rhenium123');
      type(root, 'confirm-new-password', 'Rhenium123');
      click(root, '修改密码');
    } else {
      click(root, '退出登录');
    }
    await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('Login'));
    expect(auth.state.status).toBe('anonymous');
    expect(
      fetch.mock.calls.some(([request]) =>
        request.url.endsWith(action === 'submit' ? '/password/first' : '/logout'),
      ),
    ).toBe(true);
    expect(router.currentRoute.value.query.passwordChanged).toBe(
      action === 'submit' ? '1' : undefined,
    );
    expect(document.querySelector('.p-toast-summary')?.textContent).toBe(
      action === 'submit' ? '密码已更新，请使用新密码登录。' : undefined,
    );
  },
);

it('renders three admin policy toggles and saves the legacy flag with the current revision', async () => {
  const editor = { ...fixtureUser, perms: ['system_config:view', 'system_config:update'] };
  const row = {
    key: 'auth.policy',
    value: { ...disabledPolicy, require_student_no: true },
    revision: '9007199254740997',
    updated_at: fixtureUser.updated_at,
    is_public: true,
  };
  const { root, fetch } = await start(
    '/admin/system-settings/registration',
    async (path, request) => {
      if (path === '/api/users/me') return ok(editor);
      if (path === '/api/admin/system-configs') return ok([row]);
      if (path === '/api/admin/system-configs/auth.policy' && request.method === 'PUT') {
        return ok({
          ...row,
          revision: '9007199254740998',
          value: { ...row.value, allow_legacy_login: true },
        });
      }
      return common(path);
    },
  );
  await vi.waitFor(() =>
    expect(root.querySelector('label[for="allow_legacy_login"]')?.textContent).toBe(
      '允许通过旧系统登录',
    ),
  );
  expect(root.querySelectorAll('input[role="switch"]')).toHaveLength(3);
  const toggle = root.querySelector<HTMLInputElement>('#allow_legacy_login');
  expect(toggle?.checked).toBe(false);
  toggle?.click();
  await nextTick();
  click(root, '保存设置');
  await vi.waitFor(() => expect(root.textContent).toContain('9007199254740998'));
  const write = fetch.mock.calls.find(([request]) => request.method === 'PUT')?.[0];
  expect(await write?.json()).toEqual({
    expected_revision: '9007199254740997',
    value: { ...row.value, allow_legacy_login: true },
  });
  expect(
    fetch.mock.calls.some(([request]) => request.url.endsWith('/api/auth/registration-policy')),
  ).toBe(true);
});

it('synchronizes custom public site_name on login, register, topbar, and document.title', async () => {
  const { root, router } = await start('/login', async (path) => {
    if (path === '/api/users/me') return rejected();
    if (path === '/api/auth/site-info')
      return ok({ site_name: '济大在线评测', subtitle: '算法训练平台' });
    if (path === '/api/auth/registration-policy') return ok(enabledPolicy);
    return common(path);
  });

  await vi.waitFor(() => expect(root.textContent).toContain('欢迎来到 济大在线评测!'));
  expect(root.querySelector('.layout-topbar-logo')?.textContent?.trim()).toBe('济大在线评测');
  expect(document.title).toBe('登录 - 济大在线评测');

  await router.push('/register');
  await vi.waitFor(() => expect(root.textContent).toContain('创建 济大在线评测 账户'));
  expect(document.title).toBe('注册 - 济大在线评测');
});
