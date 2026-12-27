import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, type App } from 'vue';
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
  max_role_rank: 0,
  can_update: true,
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

async function mountUserList(
  roles: string[] = ['admin'],
  perms: string[] = ['user:view:all', 'role:view', 'role:assign', 'user:update', 'user:create'],
  waitForText = row.username,
) {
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
    roles,
    perms,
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
  await vi.waitFor(() => expect(page.textContent).toContain(waitForText));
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

const hierarchyRows: AdminUser[] = [
  {
    ...row,
    id: 21,
    username: 'u_user',
    roles: [{ code: 'user', name: '普通用户' }],
    max_role_rank: 0,
  },
  {
    ...row,
    id: 22,
    username: 'u_unknown',
    roles: [{ code: 'custom_x', name: '自定义' }],
    max_role_rank: 0,
  },
  {
    ...row,
    id: 23,
    username: 'u_teacher',
    roles: [{ code: 'teacher', name: '教师' }],
    max_role_rank: 2,
  },
  {
    ...row,
    id: 24,
    username: 'u_editor',
    roles: [{ code: 'problem_editor', name: '题目管理员' }],
    max_role_rank: 3,
  },
  {
    ...row,
    id: 25,
    username: 'u_disabled_editor',
    roles: [{ code: 'user', name: '普通用户' }],
    max_role_rank: 3,
  },
  {
    ...row,
    id: 26,
    username: 'u_admin',
    roles: [{ code: 'admin', name: '管理员' }],
    max_role_rank: 4,
  },
  {
    ...row,
    id: 27,
    username: 'u_disabled_admin',
    roles: [{ code: 'user', name: '普通用户' }],
    max_role_rank: 4,
  },
  {
    ...row,
    id: 28,
    username: 'u_sysadmin',
    roles: [{ code: 'sysadmin', name: '系统管理员' }],
    max_role_rank: 5,
  },
];

function rowControls(page: HTMLElement, username: string) {
  const tr = Array.from(page.querySelectorAll('tbody tr')).find((el) =>
    el.textContent?.includes(username),
  );
  if (!tr) throw new Error(`Missing row for ${username}`);
  return {
    canEdit: !!tr.querySelector('[aria-label="编辑昵称"]'),
    canResetPassword: !!tr.querySelector('[aria-label="重设密码"]'),
    canToggleStatus: Array.from(tr.querySelectorAll('button')).some((btn) =>
      ['启用', '禁用'].includes(btn.textContent?.trim() ?? ''),
    ),
    canAssign: !!tr.querySelector('[aria-label="设置用户组"]'),
  };
}

function withServerCanUpdate(rows: AdminUser[], allowedIds: number[]): AdminUser[] {
  const allowed = new Set(allowedIds);
  return rows.map((item) => ({ ...item, can_update: allowed.has(item.id) }));
}

it('mirrors backend role hierarchy on edit and role-assign controls including disabled high-rank bindings', async () => {
  let currentRows: AdminUser[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/admin/users')
      return response({ items: currentRows, total: currentRows.length });
    throw new Error(`Unexpected request: ${pathname}`);
  });

  // 1. teacher (rank 2) with role:assign can edit/assign rank <= 2 (except self assign), cannot edit/assign rank > 2 or disabled-high-rank
  currentRows = withServerCanUpdate(hierarchyRows, [21, 22, 23]);
  const teacherView = await mountUserList(
    ['teacher'],
    ['user:view:all', 'user:update', 'role:view', 'role:assign'],
    'u_user',
  );
  expect(rowControls(teacherView.page, 'u_user')).toMatchObject({ canEdit: true, canAssign: true });
  expect(rowControls(teacherView.page, 'u_unknown')).toMatchObject({
    canEdit: true,
    canAssign: true,
  });
  expect(rowControls(teacherView.page, 'u_teacher')).toMatchObject({
    canEdit: true,
    canAssign: true,
  });
  expect(rowControls(teacherView.page, 'u_editor')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  expect(rowControls(teacherView.page, 'u_disabled_editor')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  expect(rowControls(teacherView.page, 'u_admin')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  expect(rowControls(teacherView.page, 'u_sysadmin')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  app?.unmount();
  root?.remove();

  // 1b. problem_editor (rank 3) has no role:assign, can edit user/peer editor, CANNOT edit teacher or mixed enabled-editor + disabled-teacher
  const editorRows: AdminUser[] = [
    ...withServerCanUpdate(hierarchyRows, [21, 22, 24, 25]),
    {
      ...row,
      id: 29,
      username: 'u_editor_plus_disabled_teacher',
      roles: [{ code: 'problem_editor', name: '题目管理员' }],
      max_role_rank: 3,
      can_update: false,
    },
  ];
  currentRows = editorRows;
  const editorView = await mountUserList(
    ['problem_editor'],
    ['user:view:all', 'user:update', 'role:view', 'role:view:all'],
    'u_user',
  );
  expect(rowControls(editorView.page, 'u_user')).toMatchObject({ canEdit: true, canAssign: false });
  expect(rowControls(editorView.page, 'u_teacher')).toMatchObject({
    canEdit: false,
    canResetPassword: false,
    canToggleStatus: false,
    canAssign: false,
  });
  expect(rowControls(editorView.page, 'u_editor')).toEqual({
    canEdit: true,
    canResetPassword: true,
    canToggleStatus: true,
    canAssign: false,
  });
  expect(rowControls(editorView.page, 'u_editor_plus_disabled_teacher')).toEqual({
    canEdit: false,
    canResetPassword: false,
    canToggleStatus: false,
    canAssign: false,
  });
  expect(rowControls(editorView.page, 'u_admin')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  app?.unmount();
  root?.remove();

  // 1c. dual-role [problem_editor, teacher] follows base hierarchy and can edit mixed target when server returns can_update: true
  currentRows = [
    {
      ...row,
      id: 29,
      username: 'u_editor_plus_disabled_teacher',
      roles: [{ code: 'problem_editor', name: '题目管理员' }],
      max_role_rank: 3,
      can_update: true,
    },
  ];
  const dualView = await mountUserList(
    ['problem_editor', 'teacher'],
    ['user:view:all', 'user:update', 'role:view', 'role:view:all', 'role:assign'],
    'u_editor_plus_disabled_teacher',
  );
  expect(rowControls(dualView.page, 'u_editor_plus_disabled_teacher')).toEqual({
    canEdit: true,
    canResetPassword: true,
    canToggleStatus: true,
    canAssign: false,
  });
  app?.unmount();
  root?.remove();

  // 2. admin (rank 4) can edit <= 4 (including admin & disabled_admin), cannot edit sysadmin, and can assign ONLY rank < 4
  currentRows = withServerCanUpdate(hierarchyRows, [21, 22, 23, 24, 25, 26, 27]);
  const adminView = await mountUserList(
    ['admin'],
    ['user:view:all', 'user:update', 'role:view', 'role:assign'],
    'u_user',
  );
  expect(rowControls(adminView.page, 'u_editor')).toMatchObject({ canEdit: true, canAssign: true });
  expect(rowControls(adminView.page, 'u_disabled_editor')).toMatchObject({
    canEdit: true,
    canAssign: true,
  });
  expect(rowControls(adminView.page, 'u_admin')).toMatchObject({ canEdit: true, canAssign: false });
  expect(rowControls(adminView.page, 'u_disabled_admin')).toMatchObject({
    canEdit: true,
    canAssign: false,
  });
  expect(rowControls(adminView.page, 'u_sysadmin')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  app?.unmount();
  root?.remove();

  // 3. teacher without user:update sees zero edit buttons even on equal/lower rank
  currentRows = withServerCanUpdate(hierarchyRows, []);
  const readOnlyTeacher = await mountUserList(['teacher'], ['user:view:all'], 'u_user');
  expect(rowControls(readOnlyTeacher.page, 'u_user')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  expect(rowControls(readOnlyTeacher.page, 'u_teacher')).toMatchObject({
    canEdit: false,
    canAssign: false,
  });
  app?.unmount();
  root?.remove();

  // 4. sysadmin (rank 5) sees edit & role-assign on every row including sysadmin
  currentRows = withServerCanUpdate(hierarchyRows, [21, 22, 23, 24, 25, 26, 27, 28]);
  const sysadminView = await mountUserList(['sysadmin'], ['user:view:all'], 'u_user');
  expect(rowControls(sysadminView.page, 'u_sysadmin')).toMatchObject({
    canEdit: true,
    canAssign: true,
  });
  expect(rowControls(sysadminView.page, 'u_admin')).toMatchObject({
    canEdit: true,
    canAssign: true,
  });
});

it('blocks teacher self role assignment and scopes teacher toggle with user fallback on sole teacher revoke', async () => {
  const savedRolePayloads: { path: string; body: unknown }[] = [];
  const rows: AdminUser[] = [
    {
      ...row,
      id: 8,
      username: 'self_teacher',
      roles: [{ code: 'teacher', name: '教师' }],
      max_role_rank: 2,
    },
    {
      ...row,
      id: 31,
      username: 'student_target',
      roles: [{ code: 'user', name: '普通用户' }],
      max_role_rank: 0,
    },
    {
      ...row,
      id: 32,
      username: 'sole_teacher_target',
      roles: [{ code: 'teacher', name: '教师' }],
      max_role_rank: 2,
    },
  ];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/admin/users' && request.method === 'GET') {
      return response({ items: rows, total: rows.length });
    }
    if (pathname === '/api/admin/roles' && request.method === 'GET') {
      return response([
        { id: 1, code: 'user', name: '普通用户', is_enabled: true },
        { id: 2, code: 'collaborator', name: '协作者', is_enabled: true },
        { id: 3, code: 'teacher', name: '教师', is_enabled: true },
      ]);
    }
    if (pathname.endsWith('/roles') && request.method === 'PUT') {
      savedRolePayloads.push({ path: pathname, body: await request.json() });
      return response(null);
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  const { page } = await mountUserList(
    ['teacher'],
    ['user:view:all', 'user:update', 'role:view', 'role:assign'],
    'self_teacher',
  );

  // Q1: teacher cannot assign roles to self (id === 8), while still able to edit self
  expect(rowControls(page, 'self_teacher')).toMatchObject({ canEdit: true, canAssign: false });
  expect(rowControls(page, 'student_target')).toMatchObject({ canEdit: true, canAssign: true });
  expect(rowControls(page, 'sole_teacher_target')).toMatchObject({
    canEdit: true,
    canAssign: true,
  });

  // Grant teacher to student_target ([user] -> [user, teacher])
  const studentRow = Array.from(page.querySelectorAll('tbody tr')).find((tr) =>
    tr.textContent?.includes('student_target'),
  );
  if (!studentRow) throw new Error('Missing student_target row');
  control(studentRow, '[aria-label="设置用户组"]').click();

  const toggle1 = await vi.waitFor(() => {
    const input = document.querySelector<HTMLInputElement>('#teacher-role-toggle');
    if (!input || input.disabled) throw new Error('Teacher toggle not ready');
    return input;
  });
  expect(toggle1.checked).toBe(false);
  toggle1.click();
  control(document, 'button[aria-label="确定"]').click();
  await vi.waitFor(() => expect(savedRolePayloads).toHaveLength(1));
  expect(savedRolePayloads[0]).toEqual({
    path: '/api/admin/users/31/roles',
    body: { role_ids: [1, 3] },
  });
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());

  // Revoke sole teacher on sole_teacher_target ([teacher] -> [user] fallback)
  const teacherRow = Array.from(page.querySelectorAll('tbody tr')).find((tr) =>
    tr.textContent?.includes('sole_teacher_target'),
  );
  if (!teacherRow) throw new Error('Missing sole_teacher_target row');
  control(teacherRow, '[aria-label="设置用户组"]').click();

  const toggle2 = await vi.waitFor(() => {
    const input = document.querySelector<HTMLInputElement>('#teacher-role-toggle');
    if (!input || input.disabled) throw new Error('Teacher toggle 2 not ready');
    return input;
  });
  expect(toggle2.checked).toBe(true);
  toggle2.click();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain(
      '将自动为该用户保留普通用户（User）角色',
    ),
  );
  control(document, 'button[aria-label="确定"]').click();
  await vi.waitFor(() => expect(savedRolePayloads).toHaveLength(2));
  expect(savedRolePayloads[1]).toEqual({
    path: '/api/admin/users/32/roles',
    body: { role_ids: [1] },
  });
});

it('reveals, copies, hides, and clears the default password on demand without prefetching', async () => {
  const revealed = 'InitPass2026';
  let revealCalls = 0;
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  });

  fetchResponse.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/api/admin/users') {
      return response({
        items: [row, { ...row, id: 10, username: 'target_b', nickname: '目标二' }],
        page: 1,
        page_size: 15,
        total: 2,
      });
    }
    if (url.pathname === '/api/admin/users/default-password' && request.method === 'GET') {
      revealCalls += 1;
      return response({ password: revealed });
    }
    throw new Error(`Unexpected request: ${request.method} ${url.pathname}`);
  });

  const { page, toast } = await mountUserList();
  const button = (label: string) => control(document, `button[aria-label="${label}"]`);
  const dialog = () => document.querySelector('[role="dialog"]');
  const revealedValue = () => dialog()?.querySelector('[data-testid="default-password-value"]');

  // Opening the dialog and choosing OWNER_DEFAULT fires zero reveal requests.
  control(page, '[aria-label="重设密码"]').click();
  await vi.waitFor(() => expect(dialog()).toBeTruthy());
  expect(revealCalls).toBe(0);
  expect(revealedValue()).toBeNull();
  button('设置为初始密码').click();
  await vi.waitFor(() => expect(dialog()?.textContent).toContain('用户首次登录须强制修改密码'));
  expect(revealCalls).toBe(0);
  expect(revealedValue()).toBeNull();

  // Explicit click fetches on demand and displays hide/copy controls.
  button('查看默认密码').click();
  await vi.waitFor(() => expect(revealedValue()?.textContent?.trim()).toBe(revealed));
  expect(revealCalls).toBe(1);

  button('复制默认密码').click();
  await vi.waitFor(() => {
    expect(writeText).toHaveBeenCalledExactlyOnceWith(revealed);
    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ severity: 'success', summary: '默认密码已复制。' }),
    );
  });

  // Hiding clears plaintext from DOM immediately.
  button('隐藏默认密码').click();
  await vi.waitFor(() => expect(revealedValue()).toBeNull());
  expect(dialog()?.textContent).not.toContain(revealed);

  // Re-revealing and closing dialog clears plaintext immediately on the first tick (before leave transition finishes).
  for (const closeTrigger of ['cancel', 'close-icon', 'escape'] as const) {
    if (!dialog()) {
      control(page, '[aria-label="重设密码"]').click();
      await vi.waitFor(() => expect(dialog()).toBeTruthy());
    }
    button('查看默认密码').click();
    await vi.waitFor(() => expect(revealedValue()?.textContent?.trim()).toBe(revealed));
    expect(document.body.textContent).toContain(revealed);

    if (closeTrigger === 'cancel') {
      button('取消').click();
    } else if (closeTrigger === 'close-icon') {
      const closeBtn = dialog()?.querySelector<HTMLButtonElement>('.p-dialog-close-button');
      if (!closeBtn) throw new Error('Missing dialog close button');
      closeBtn.click();
    } else {
      document.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }),
      );
    }

    // First DOM tick assertion — do NOT wait for PrimeVue Dialog leave transition to complete.
    await nextTick();
    expect(document.body.textContent).not.toContain(revealed);
    expect(document.querySelector('[data-testid="default-password-value"]')).toBeNull();
    await vi.waitFor(() => expect(dialog()).toBeNull());
    expect(document.body.classList.contains('p-overflow-hidden')).toBe(false);
  }
  expect(revealCalls).toBe(4);

  const secondTarget = page.querySelectorAll<HTMLButtonElement>('[aria-label="重设密码"]')[1];
  if (!secondTarget) throw new Error('Missing second target');
  secondTarget.click();
  await vi.waitFor(() => expect(dialog()).toBeTruthy());
  expect(revealedValue()).toBeNull();
  expect(dialog()?.textContent).not.toContain(revealed);
  expect(revealCalls).toBe(4);
});

it('suppresses in-flight default-password responses after closing or unmounting and handles unavailable errors safely', async () => {
  const revealed = 'StalePass2026';
  let resolveReveal: ((res: Response) => void) | undefined;
  let mode: 'pending' | 'unavailable' = 'pending';

  fetchResponse.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/api/admin/users') {
      return response({
        items: [row, { ...row, id: 10, username: 'target_b', nickname: '目标二' }],
        page: 1,
        page_size: 15,
        total: 2,
      });
    }
    if (url.pathname === '/api/admin/users/default-password' && request.method === 'GET') {
      if (mode === 'unavailable') {
        return new Response(
          JSON.stringify({
            code: 'INITIAL_PASSWORD_MODE_UNAVAILABLE',
            message: '固定初始密码模式不可用',
            data: null,
            trace_id: 'trace-unavailable',
          }),
          { status: 400, headers: { 'Content-Type': 'application/json' } },
        );
      }
      return new Promise<Response>((resolve) => {
        resolveReveal = resolve;
      });
    }
    throw new Error(`Unexpected request: ${request.method} ${url.pathname}`);
  });

  const { page, toast } = await mountUserList();
  const button = (label: string) => control(document, `button[aria-label="${label}"]`);
  const dialog = () => document.querySelector('[role="dialog"]');
  const revealedValue = () => dialog()?.querySelector('[data-testid="default-password-value"]');

  // Trigger reveal, close dialog while request is in flight, then open another target before resolving.
  control(page, '[aria-label="重设密码"]').click();
  await vi.waitFor(() => expect(dialog()).toBeTruthy());
  button('查看默认密码').click();
  await vi.waitFor(() => expect(resolveReveal).toBeDefined());
  button('取消').click();
  await vi.waitFor(() => expect(dialog()).toBeNull());

  const secondTarget = page.querySelectorAll<HTMLButtonElement>('[aria-label="重设密码"]')[1];
  if (!secondTarget) throw new Error('Missing second target');
  secondTarget.click();
  await vi.waitFor(() => expect(dialog()).toBeTruthy());

  // Resolve stale request from first target -> must NOT populate second target's dialog.
  resolveReveal?.(response({ password: revealed }));
  await nextTick();
  await Promise.resolve();
  expect(revealedValue()).toBeNull();
  expect(dialog()?.textContent).not.toContain(revealed);

  // Unavailable server configuration shows error without displaying any password.
  mode = 'unavailable';
  button('查看默认密码').click();
  await vi.waitFor(() =>
    expect(dialog()?.querySelector('[role="alert"]')?.textContent).toContain(
      '固定初始密码模式不可用',
    ),
  );
  expect(revealedValue()).toBeNull();
  expect(toast).toHaveBeenCalledWith(
    expect.objectContaining({
      severity: 'error',
      summary: '固定初始密码模式不可用，请检查服务端配置。',
    }),
  );

  // Trigger reveal and unmount while in flight -> resolves safely without error.
  mode = 'pending';
  resolveReveal = undefined;
  button('查看默认密码').click();
  await vi.waitFor(() => expect(resolveReveal).toBeDefined());
  app?.unmount();
  app = undefined;
  resolveReveal?.(response({ password: revealed }));
  await Promise.resolve();
  expect(document.body.textContent).not.toContain(revealed);
});
