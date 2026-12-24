import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import type { AdminUser } from '@/features/admin/api';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import UserList from './UserList.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

const row: AdminUser = {
  id: 9,
  username: 'student',
  nickname: '测试用户',
  is_disabled: false,
  password_initialized: true,
  profile: {},
  roles: [{ code: 'student', name: '学生' }],
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
};
const requestError = '请求失败，请稍后重试';
const emptyText = '没有匹配的用户。';

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

function response(data: unknown) {
  return Response.json({ code: 'OK', data });
}

async function mountUserList() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: UserList }],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'operator',
    nickname: '管理员',
    password_initialized: true,
    roles: [],
    perms: ['user:view:all', 'role:view', 'role:assign', 'user:update', 'user:create'],
  };
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp({ render: () => [h(Toast, { position: 'top-center' }), h(UserList)] })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  const toast = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);
  await vi.waitFor(() => expect(page.textContent).toContain(row.username));
  return { page, toast };
}

function control(container: ParentNode, selector: string) {
  const item = container.querySelector<HTMLButtonElement>(selector);
  if (!item) throw new Error(`Missing button: ${selector}`);
  return item;
}

it('retries the failed second page with the submitted search and shows empty only after success', async () => {
  const requests: { page: string | null; keyword: string | null; size: string | null }[] = [];
  let secondPageReads = 0;
  fetchResponse.mockImplementation(async (request) => {
    const { pathname, searchParams } = new URL(request.url, 'http://localhost');
    if (pathname !== '/api/admin/users') throw new Error(`Unexpected request: ${pathname}`);
    const page = searchParams.get('page');
    requests.push({
      page,
      keyword: searchParams.get('keyword'),
      size: searchParams.get('page_size'),
    });
    if (page === '2') {
      if (++secondPageReads === 1) {
        return Response.json({ code: 'UNAVAILABLE', message: 'offline' }, { status: 503 });
      }
      return response({ items: [], total: 0 });
    }
    return response({ items: [row], total: 21 });
  });
  const { page, toast } = await mountUserList();
  const search = page.querySelector<HTMLInputElement>('input[aria-label="用户关键词"]');
  if (!search) throw new Error('Missing user keyword filter');
  const group = search.closest('.p-inputgroup');
  expect(group?.querySelector('button[type="submit"]')).toBeTruthy();
  expect(group?.classList).toContain('sm:w-[19rem]');
  expect(group?.classList).toContain('shrink-0');
  const toolbar = group?.closest('#functionArea form');
  expect(toolbar?.classList).toContain('sm:flex-nowrap');
  expect(toolbar?.querySelector('button[type="button"]')?.textContent?.trim()).toBe('+ 创建');
  const detail = control(page, '[aria-label="查看 student 的详情"]');
  expect(detail.classList).not.toContain('p-button-text');
  expect(detail.classList).toContain('h-9');
  expect(detail.getAttribute('aria-haspopup')).toBe('dialog');
  search.value = '  student  ';
  search.dispatchEvent(new Event('input'));
  control(page, '[aria-label="搜索用户"]').click();
  await vi.waitFor(() => {
    expect(requests.at(-1)).toEqual({ page: '1', keyword: 'student', size: '15' });
    expect(control(page, '.p-paginator-next').disabled).toBe(false);
  });

  control(page, '.p-paginator-next').click();
  await vi.waitFor(() =>
    expect(toast).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ severity: 'error', summary: requestError }),
    ),
  );
  expect(requests.at(-1)).toEqual({ page: '2', keyword: 'student', size: '15' });
  expect(page.textContent).not.toContain(emptyText);
  expect(page.textContent).not.toContain(requestError);
  expect(document.querySelector('.p-toast-top-center [role="alert"]')?.textContent).toContain(
    requestError,
  );

  search.value = 'unsent query';
  search.dispatchEvent(new Event('input'));
  const retry = Array.from(page.querySelectorAll('button')).find(
    (button) => button.textContent?.trim() === '重试',
  );
  if (!retry) throw new Error('Missing user-list retry');
  retry.click();
  await vi.waitFor(() => expect(page.textContent).toContain(emptyText));
  expect(requests.slice(-2)).toEqual([
    { page: '2', keyword: 'student', size: '15' },
    { page: '2', keyword: 'student', size: '15' },
  ]);
  expect(toast).toHaveBeenCalledTimes(1);
});

const roleWarning = '当前用户包含已禁用或不可分配的角色，无法修改角色。';

it.each([false, true])(
  'keeps role controls disabled and only reports the corresponding warning or error (query failed: %s)',
  async (rolesFail) => {
    const user: AdminUser = {
      ...row,
      roles: [...row.roles, { code: 'legacy', name: '旧角色' }],
    };
    let finishRoles: (result: Response) => void = () => {};
    const roleResponse = new Promise<Response>((resolve) => {
      finishRoles = resolve;
    });
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/admin/users') return response({ items: [user], total: 1 });
      if (pathname === '/api/admin/roles') return roleResponse;
      throw new Error(`Unexpected request: ${pathname}`);
    });
    const { page, toast } = await mountUserList();
    control(page, '[aria-label="设置用户组"]').click();
    const dialog = await vi.waitFor(() => {
      const panel = document.querySelector('[role="dialog"]');
      if (!panel) throw new Error('Missing role dialog');
      return panel;
    });
    const save = control(dialog, 'button[aria-label="确定"]');
    expect(save.disabled).toBe(true);
    expect(toast).not.toHaveBeenCalled();

    finishRoles(
      rolesFail
        ? Response.json({ code: 'UNAVAILABLE', message: 'offline' }, { status: 503 })
        : response([
            { id: 1, code: 'student', name: '学生', is_enabled: true },
            { id: 2, code: 'legacy', name: '旧角色', is_enabled: false },
          ]),
    );
    await vi.waitFor(() => {
      expect(toast).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          severity: rolesFail ? 'error' : 'warn',
          summary: rolesFail ? requestError : roleWarning,
        }),
      );
    });
    expect(save.disabled).toBe(true);
    const selector = dialog.querySelector('[role="combobox"][aria-label="角色"]');
    expect(selector?.getAttribute('tabindex')).toBe('-1');
  },
);

it.each([false, true])(
  'requires a second action for server-default reset and handles unavailability safely (%s)',
  async (fail) => {
    const bodies: unknown[] = [];
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url);
      if (pathname === '/api/admin/users' && request.method === 'GET') {
        return response({
          items: [row, { ...row, id: 10, username: 'another_student' }],
          total: 2,
        });
      }
      if (pathname !== '/api/admin/users/9' || request.method !== 'PUT')
        throw new Error('Unexpected request');
      bodies.push(await request.json());
      return fail
        ? Response.json(
            { code: 'INITIAL_PASSWORD_MODE_UNAVAILABLE', message: '未批准的服务端说明' },
            { status: 400 },
          )
        : response({ ...row, password_initialized: false });
    });
    const { page, toast } = await mountUserList();
    const button = (label: string) => control(document, `button[aria-label="${label}"]`);
    const dialog = () => document.querySelector('[role="dialog"]');
    const password = () => dialog()?.querySelector<HTMLInputElement>('input[type="password"]');
    control(page, '[aria-label="重设密码"]').click();
    await vi.waitFor(() => expect(password()).toBeTruthy());
    const initialInput = password();
    if (!initialInput) throw new Error('Missing password input');
    initialInput.value = 'SyntheticOnly8!';
    initialInput.dispatchEvent(new Event('input'));
    button('设置为初始密码').click();
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('用户首次登录须强制修改密码'));
    expect(password()).toBeNull();
    expect(bodies).toEqual([]);
    button('取消').click();
    await vi.waitFor(() => expect(dialog()).toBeNull());
    const other = page.querySelectorAll<HTMLButtonElement>('[aria-label="重设密码"]')[1];
    if (!other) throw new Error('Missing alternate target');
    other.click();
    await vi.waitFor(() => expect(password()?.value).toBe(''));
    expect(button('确认修改').disabled).toBe(true);
    button('取消').click();
    await vi.waitFor(() => expect(dialog()).toBeNull());

    control(page, '[aria-label="重设密码"]').click();
    await vi.waitFor(() => expect(password()?.value).toBe(''));
    button('设置为初始密码').click();
    await vi.waitFor(() => expect(button('确认修改').disabled).toBe(false));
    button('确认修改').click();
    button('确认修改').click();
    await vi.waitFor(() => expect(toast).toHaveBeenCalledTimes(1));
    expect(bodies).toEqual([{ reset_password_mode: 'OWNER_DEFAULT' }]);
    if (fail) {
      expect(toast).toHaveBeenCalledWith(
        expect.objectContaining({
          severity: 'error',
          summary: '固定初始密码模式不可用，请选择其他方式。',
        }),
      );
      expect(dialog()?.textContent).toContain('用户首次登录须强制修改密码');
      expect(password()).toBeNull();
    } else {
      await vi.waitFor(() => expect(dialog()).toBeNull());
    }
  },
);
