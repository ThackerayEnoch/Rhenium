import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { Language } from '@/features/submissions/api';
import ContestForm from './ContestForm.vue';

vi.mock('md-editor-v3', () => ({ MdEditor: { render: () => null }, config: vi.fn() }));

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

async function mountForm(path: string, languages: Language[]) {
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    const detail = {
      id: 4,
      title: '测试比赛',
      start_time: '2026-12-22T12:00:00Z',
      end_time: '2026-12-22T14:00:00Z',
      access_mode: 'public',
      is_visible: true,
      hide_admin_in_rank: false,
      language_ids: [17],
      problems: [],
      collaborators: [],
      can_edit_core: true,
      can_manage: false,
    };
    const data = pathname === '/api/languages' ? languages : detail;
    return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      {
        path: '/admin/contests',
        name: 'AdminContests',
        component: { template: '<div>list</div>' },
      },
      { path: '/:contestId?', component: ContestForm },
    ],
  });
  await router.push(path);
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'editor',
    nickname: 'Editor',
    password_initialized: true,
    roles: [],
    perms: ['contest:create'],
  };

  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(ContestForm)
    .use(router)
    .use(ToastService)
    .use(PrimeVue)
    .provide(authSessionKey, auth);
  app.mount(container);
  return { container, router };
}

const optimized: Language = {
  id: 17,
  name: 'C 11 With O2',
  description: '编译优化 -O2',
  is_spj: false,
  sort_order: 0,
};

it('labels the fallback language checkbox and shows its original description', async () => {
  const { container } = await mountForm('/', [optimized]);
  const label = await vi.waitFor(() => {
    const element = container.querySelector('#contest-languages label[for="language-17"]');
    if (!element) throw new Error('Missing language label');
    return element;
  });
  expect(container.querySelector<HTMLInputElement>('#language-17')?.checked).toBe(true);
  label.dispatchEvent(new MouseEvent('mouseenter'));
  await vi.waitFor(() =>
    expect(document.querySelector('[role="tooltip"]')?.textContent).toBe('编译优化 -O2'),
  );
  label.dispatchEvent(new MouseEvent('mouseleave'));
  expect(label.textContent?.trim()).toBe('C With O2');
});

it.each([
  { path: '/', selected: ['language-10', 'language-11'] },
  { path: '/4', selected: ['language-17'] },
  { path: '/?copy=4', selected: ['language-17'] },
])(
  'preserves source languages when editing or copying and defaults fresh contests ($path)',
  async ({ path, selected }) => {
    const { container } = await mountForm(path, [
      { id: 10, name: 'C 11', is_spj: false, sort_order: 0 },
      { id: 11, name: 'C++ 11', is_spj: true, sort_order: 1 },
      optimized,
    ]);
    await vi.waitFor(() => {
      const checked = Array.from(container.querySelectorAll('#contest-languages input:checked'));
      expect(checked.map(({ id }) => id)).toEqual(selected);
    });
  },
);

it('explains visibility and signup for all three access modes', async () => {
  const { container } = await mountForm('/', []);
  const help = await vi.waitFor(() => {
    const icon = container.querySelector('label .fa-circle-question');
    if (!icon) throw new Error('Missing access help icon');
    return icon;
  });
  help.dispatchEvent(new MouseEvent('mouseenter'));
  await vi.waitFor(() => {
    const tooltip = document.querySelector('[role="tooltip"]')?.textContent;
    expect(tooltip).toContain('公开：比赛可见时');
    expect(tooltip).toContain('不开放自行报名');
    expect(tooltip).toContain('输入密码报名');
  });
  help.dispatchEvent(new MouseEvent('mouseleave'));
});

it('opens the lineup dialog without ReferenceError when clicking edit contest problems', async () => {
  const { container } = await mountForm('/', [optimized]);
  const trigger = await vi.waitFor(() => {
    const button = container.querySelector<HTMLButtonElement>('#contest-lineup');
    if (!button) throw new Error('Missing lineup button');
    return button;
  });
  trigger.click();
  await vi.waitFor(() => {
    const dialog = document.querySelector('[role="dialog"]');
    expect(dialog?.textContent).toContain('选择题目');
    expect(dialog?.textContent).toContain('+ 添加题目');
  });
});

it('creates a contest and redirects to AdminContests without ReferenceError on createdId', async () => {
  const { container, router } = await mountForm('/', [optimized]);
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/languages') {
      return Response.json({ code: 'OK', data: [optimized] });
    }
    if (pathname === '/api/tags') {
      return Response.json({ code: 'OK', data: [] });
    }
    if (pathname === '/api/problems' || pathname === '/api/admin/problems') {
      return Response.json({
        code: 'OK',
        data: {
          items: [{ id: 101, title: 'A+B', tags: [], submission_count: 10, ac_count: 5 }],
          total: 1,
        },
      });
    }
    if (pathname === '/api/admin/contests' && request.method === 'POST') {
      return Response.json({ code: 'OK', data: { id: 99 } });
    }
    if (pathname === '/api/admin/contests/99/problems' && request.method === 'PUT') {
      return Response.json({ code: 'OK', data: [] });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  const titleInput = await vi.waitFor(() => {
    const input = container.querySelector<HTMLInputElement>('#contest-title');
    if (!input) throw new Error('Missing contest title');
    return input;
  });
  titleInput.value = '新生赛';
  titleInput.dispatchEvent(new Event('input'));

  // Open lineup dialog, open picker, pick problem 101 by clicking its table row, save picker & lineup, then save contest.
  container.querySelector<HTMLButtonElement>('#contest-lineup')?.click();
  const addButton = await vi.waitFor(() => {
    const btn = Array.from(
      document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'),
    ).find((item) => item.textContent?.includes('+ 添加题目'));
    if (!btn) throw new Error('Missing add problem button');
    return btn;
  });
  addButton.click();
  const pickerRow = await vi.waitFor(() => {
    const dialogs = Array.from(document.querySelectorAll('[role="dialog"]'));
    const picker = dialogs.find((el) => el.textContent?.includes('题目列表'));
    const row = Array.from(picker?.querySelectorAll('tbody tr') ?? []).find((el) =>
      el.textContent?.includes('A+B'),
    );
    if (!row) throw new Error('Missing problem picker row');
    return { picker: picker!, row };
  });
  pickerRow.row.dispatchEvent(new MouseEvent('click', { bubbles: true }));
  const confirmPicker = Array.from(
    pickerRow.picker.querySelectorAll<HTMLButtonElement>('button'),
  ).find((btn) => btn.textContent?.trim() === '保存');
  if (!confirmPicker) throw new Error('Missing picker save');
  confirmPicker.click();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('A+B'),
  );
  const saveLineup = Array.from(
    document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'),
  ).find((btn) => btn.textContent?.trim() === '保存');
  if (!saveLineup) throw new Error('Missing lineup save');
  saveLineup.click();
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());

  const submitBtn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '保存',
  );
  if (!submitBtn) throw new Error('Missing form save');
  submitBtn.click();
  await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('AdminContests'));
});

it('hides password input behind change-password button when editing a protected contest with saved password', async () => {
  const puts: unknown[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/languages') {
      return Response.json({ code: 'OK', data: [optimized] });
    }
    if (pathname === '/api/admin/contests/4' && request.method === 'GET') {
      return Response.json({
        code: 'OK',
        data: {
          id: 4,
          title: '保护赛',
          start_time: '2026-12-22T12:00:00Z',
          end_time: '2026-12-22T14:00:00Z',
          access_mode: 'protected',
          has_password: true,
          is_visible: true,
          hide_admin_in_rank: true,
          open_case_result: false,
          code_share: false,
          language_ids: [17],
          problems: [{ problem_id: 101, display_seq: 0 }],
          collaborators: [],
          can_edit_core: true,
          can_manage: false,
        },
      });
    }
    if (pathname === '/api/contests/4/problems') {
      return Response.json({
        code: 'OK',
        data: [{ problem_id: 101, display_seq: 0, title: 'A+B' }],
      });
    }
    if (pathname === '/api/admin/contests/4' && request.method === 'PUT') {
      puts.push(await request.json());
      return Response.json({ code: 'OK', data: null });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:contestId?', component: ContestForm }],
  });
  await router.push('/4');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'editor',
    nickname: 'Editor',
    password_initialized: true,
    roles: [],
    perms: ['contest:update:all'],
  };
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(ContestForm)
    .use(router)
    .use(ToastService)
    .use(PrimeVue)
    .provide(authSessionKey, auth);
  app.mount(container);

  const changeBtn = await vi.waitFor(() => {
    const btn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find((el) =>
      el.textContent?.includes('更改比赛密码'),
    );
    if (!btn) throw new Error('Missing change password button');
    return btn;
  });
  expect(container.querySelector('#contest-password')).toBeNull();
  expect(container.textContent).toContain('已设置密码');

  // Editing title and saving without changing password must succeed and omit password.
  const titleInput = container.querySelector<HTMLInputElement>('#contest-title');
  if (!titleInput) throw new Error('Missing contest title input');
  titleInput.value = '保护赛（已更新）';
  titleInput.dispatchEvent(new Event('input'));
  const saveBtn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
    (el) => el.textContent?.trim() === '保存',
  );
  if (!saveBtn) throw new Error('Missing save button');
  saveBtn.click();
  await vi.waitFor(() => expect(puts).toHaveLength(1));
  expect((puts[0] as { password?: string }).password).toBeUndefined();

  // Clicking change password reveals input; cancelling hides it again.
  changeBtn.click();
  await vi.waitFor(() => expect(container.querySelector('#contest-password')).not.toBeNull());
  const cancelBtn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find((el) =>
    el.textContent?.includes('取消更改'),
  );
  cancelBtn?.click();
  await vi.waitFor(() => expect(container.querySelector('#contest-password')).toBeNull());

  // Lineup dialog displays visible sequence number and letter badge.
  container.querySelector<HTMLButtonElement>('#contest-lineup')?.click();
  await vi.waitFor(() => {
    const dialog = document.querySelector('[role="dialog"]');
    const seqInput = dialog?.querySelector<HTMLInputElement>('input[aria-label="题号"]');
    expect(seqInput?.value).toBe('0');
    expect(dialog?.textContent).toContain('A');
  });
});

it('displays username, distinct student_no, inactive badges, roster count/filter, and enforces active-only collaborators without false warnings', async () => {
  const resolveCalls: unknown[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/languages') {
      return Response.json({ code: 'OK', data: [optimized] });
    }
    if (pathname === '/api/admin/contests/4' && request.method === 'GET') {
      return Response.json({
        code: 'OK',
        data: {
          id: 4,
          title: '名单测试赛',
          start_time: '2026-12-22T12:00:00Z',
          end_time: '2026-12-22T14:00:00Z',
          access_mode: 'private',
          has_password: false,
          is_visible: true,
          hide_admin_in_rank: true,
          open_case_result: false,
          code_share: false,
          language_ids: [17],
          problems: [{ problem_id: 101, display_seq: 0 }],
          collaborators: [],
          can_edit_core: true,
          can_manage: true,
        },
      });
    }
    if (pathname === '/api/contests/4/problems') {
      return Response.json({
        code: 'OK',
        data: [{ problem_id: 101, display_seq: 0, title: 'A+B' }],
      });
    }
    if (pathname === '/api/admin/contests/4/participants' && request.method === 'GET') {
      return Response.json({
        code: 'OK',
        data: [
          {
            user_id: 11,
            username: 'alice_01',
            nickname: '爱丽丝',
            student_no: '20220001',
            is_disabled: false,
            is_expired: false,
          },
          {
            user_id: 12,
            username: '202231222023',
            nickname: '已过期同学',
            student_no: '202231222023',
            is_disabled: false,
            is_expired: true,
          },
        ],
      });
    }
    if (pathname === '/api/admin/contests/users/resolve' && request.method === 'POST') {
      const body = (await request.json()) as { usernames?: string[]; student_nos?: string[] };
      resolveCalls.push(body);
      if (body.usernames?.includes('disabled_stu')) {
        return Response.json({
          code: 'OK',
          data: {
            matched: [
              {
                user_id: 13,
                username: 'disabled_stu',
                nickname: '停用学生',
                student_no: null,
                is_disabled: true,
                is_expired: false,
              },
            ],
            unmatched_usernames: [],
            unmatched_student_nos: [],
          },
        });
      }
      if (body.usernames?.includes('active_helper')) {
        return Response.json({
          code: 'OK',
          data: {
            matched: [
              {
                user_id: 21,
                username: 'active_helper',
                nickname: '有效助教',
                student_no: null,
                is_disabled: false,
                is_expired: false,
              },
            ],
            unmatched_usernames: [],
            unmatched_student_nos: ['active_helper'],
          },
        });
      }
      if (body.usernames?.includes('expired_helper')) {
        return Response.json({
          code: 'OK',
          data: {
            matched: [
              {
                user_id: 22,
                username: 'expired_helper',
                nickname: '过期助教',
                student_no: null,
                is_disabled: false,
                is_expired: true,
              },
            ],
            unmatched_usernames: [],
            unmatched_student_nos: ['expired_helper'],
          },
        });
      }
      return Response.json({
        code: 'OK',
        data: {
          matched: [],
          unmatched_usernames: body.usernames ?? [],
          unmatched_student_nos: body.student_nos ?? [],
        },
      });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:contestId?', component: ContestForm }],
  });
  await router.push('/4');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'editor',
    nickname: 'Editor',
    password_initialized: true,
    roles: [],
    perms: ['contest:update:all'],
  };
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(ContestForm)
    .use(router)
    .use(ToastService)
    .use(PrimeVue)
    .provide(authSessionKey, auth);
  const notice = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(container);

  await vi.waitFor(() => expect(container.textContent).toContain('已选 2 / 共 2 人'));
  // Active user with distinct student_no displays BOTH username and student_no, with NO inactive badge
  expect(container.textContent).toContain('alice_01');
  expect(container.textContent).toContain('学号 20220001');
  // Expired user displays 已过期 badge; active user card has no badge
  const labels = [...container.querySelectorAll('label')].filter((el) =>
    el.querySelector('input[type="checkbox"]'),
  );
  const aliceCard = labels.find((el) => el.textContent?.includes('alice_01'));
  const expiredCard = labels.find((el) => el.textContent?.includes('202231222023'));
  expect(aliceCard?.textContent).not.toContain('已禁用');
  expect(aliceCard?.textContent).not.toContain('已过期');
  expect(expiredCard?.textContent).toContain('已过期');
  expect(expiredCard?.textContent).not.toContain('已禁用');

  // Resolve a disabled participant -> appended and marked 已禁用
  const rosterInput = container.querySelector<HTMLTextAreaElement>('#contest-roster');
  if (!rosterInput) throw new Error('Missing roster textarea');
  rosterInput.value = 'disabled_stu';
  rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('已选 3 / 共 3 人'));
  expect(container.textContent).toContain('disabled_stu');
  expect(container.textContent).toContain('已禁用');

  // Filter roster by username
  const filterInput = container.querySelector<HTMLInputElement>('input[aria-label="筛选学生名单"]');
  if (!filterInput) throw new Error('Missing roster filter input');
  filterInput.value = 'alice_01';
  filterInput.dispatchEvent(new Event('input'));
  await vi.waitFor(() => expect(container.textContent).not.toContain('disabled_stu'));
  expect(container.textContent).toContain('alice_01');

  // Expand advanced settings & test collaborator lookup:
  // 1) active_helper matched by username only (with unmatched_student_nos: ['active_helper']) must NOT emit unmatched toast
  const advBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find((b) =>
    b.textContent?.includes('高级设置'),
  );
  advBtn?.click();
  const multiSelect = container.querySelector<HTMLElement>('.p-multiselect');
  multiSelect?.click();
  const collabInput = await vi.waitFor(() => {
    const input = document.querySelector<HTMLInputElement>(
      'input[placeholder="输入完整用户名或学号..."]',
    );
    if (!input) throw new Error('Missing collaborator search input');
    return input;
  });
  notice.mockClear();
  collabInput.value = 'active_helper';
  collabInput.dispatchEvent(new Event('input'));
  document.querySelector<HTMLButtonElement>('button[aria-label="搜索协助用户"]')?.click();
  await vi.waitFor(() => expect(document.body.textContent).toContain('active_helper'));
  expect(notice).not.toHaveBeenCalled();

  // 2) expired_helper must be rejected from collaborator selection with a clear warning toast
  collabInput.value = 'expired_helper';
  collabInput.dispatchEvent(new Event('input'));
  document.querySelector<HTMLButtonElement>('button[aria-label="搜索协助用户"]')?.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'warn',
        summary: expect.stringContaining('已禁用或已过期账号不能设为协助用户'),
      }),
    ),
  );
  expect(document.body.textContent).not.toContain('过期助教');
  expect(resolveCalls.length).toBeGreaterThanOrEqual(3);
});
