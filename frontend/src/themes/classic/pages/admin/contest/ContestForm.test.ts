import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { Language } from '@/features/submissions/api';
import {
  matchUsersForToken,
  normalizeAsciiUsername,
  normalizeStudentNo,
} from '@/features/admin/contestForm';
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
      const directory = [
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
        {
          user_id: 13,
          username: 'disabled_stu',
          nickname: '停用学生',
          student_no: null,
          is_disabled: true,
          is_expired: false,
        },
        {
          user_id: 21,
          username: 'active_helper',
          nickname: '有效助教',
          student_no: null,
          is_disabled: false,
          is_expired: false,
        },
        {
          user_id: 22,
          username: 'expired_helper',
          nickname: '过期助教',
          student_no: null,
          is_disabled: false,
          is_expired: true,
        },
      ];
      const requestedUsernames = body.usernames ?? [];
      const requestedStudentNos = body.student_nos ?? [];
      const matched = directory.filter(
        (u) =>
          requestedUsernames.some(
            (name) => normalizeAsciiUsername(name) === normalizeAsciiUsername(u.username),
          ) ||
          requestedStudentNos.some(
            (no) => u.student_no !== null && normalizeStudentNo(no) === u.student_no,
          ),
      );
      return Response.json({
        code: 'OK',
        data: {
          matched,
          unmatched_usernames: requestedUsernames.filter(
            (name) =>
              !matched.some(
                (u) => normalizeAsciiUsername(u.username) === normalizeAsciiUsername(name),
              ),
          ),
          unmatched_student_nos: requestedStudentNos.filter(
            (no) => !matched.some((u) => u.student_no === normalizeStudentNo(no)),
          ),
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

  await vi.waitFor(() => expect(container.textContent).toContain('目标 2 人'));
  expect(container.textContent).toContain('（无变更）');
  const rosterInput = container.querySelector<HTMLTextAreaElement>('#contest-roster');
  if (!rosterInput) throw new Error('Missing roster textarea');
  expect(rosterInput.value).toBe('alice_01\n202231222023');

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

  // Resolve full target including disabled_stu -> marked 待新增 + 已禁用
  rosterInput.value = 'alice_01\n202231222023\ndisabled_stu';
  rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('目标 3 人'));
  expect(container.textContent).toContain('+新增 1');
  expect(container.textContent).toContain('待新增');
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

interface RosterUserFixture {
  user_id: number;
  username: string;
  nickname: string;
  student_no: string | null;
  is_disabled: boolean;
  is_expired: boolean;
}

function buildBackendResolveResponse(
  body: { usernames?: string[]; student_nos?: string[] },
  directory: readonly RosterUserFixture[],
) {
  const reqUsernames = body.usernames ?? [];
  const reqStudentNos = body.student_nos ?? [];
  const reqUsernameKeys = new Set(
    reqUsernames
      .map((name) => normalizeAsciiUsername(name))
      .filter((key): key is string => key !== null),
  );
  const reqStudentNoKeys = new Set(
    reqStudentNos.map((no) => normalizeStudentNo(no)).filter((key): key is string => key !== null),
  );
  const matchedMap = new Map<number, RosterUserFixture>();
  const matchedUsernameKeys = new Set<string>();
  const matchedStudentNoKeys = new Set<string>();
  for (const user of directory) {
    const uKey = normalizeAsciiUsername(user.username);
    const hitUser = uKey !== null && reqUsernameKeys.has(uKey);
    const hitNo = user.student_no !== null && reqStudentNoKeys.has(user.student_no);
    if (hitUser || hitNo) {
      matchedMap.set(user.user_id, user);
      if (uKey !== null && reqUsernameKeys.has(uKey)) matchedUsernameKeys.add(uKey);
      if (user.student_no !== null && reqStudentNoKeys.has(user.student_no)) {
        matchedStudentNoKeys.add(user.student_no);
      }
    }
  }
  const matched = [...matchedMap.values()];
  return {
    matched,
    unmatched_usernames: reqUsernames.filter((name) => {
      const k = normalizeAsciiUsername(name);
      return k === null || !matchedUsernameKeys.has(k);
    }),
    unmatched_student_nos: reqStudentNos.filter((no) => {
      const k = normalizeStudentNo(no);
      return k === null || !matchedStudentNoKeys.has(k);
    }),
  };
}

async function mountRosterContest(options: {
  path: string;
  baseline: RosterUserFixture[];
  directory: RosterUserFixture[];
  onResolve?: (
    body: { usernames?: string[]; student_nos?: string[] },
    defaultResponse: ReturnType<typeof buildBackendResolveResponse>,
  ) => Promise<Response> | Response;
  onListParticipants?: () => Promise<Response> | Response;
  onWrite?: (
    method: string,
    pathname: string,
    body: unknown,
  ) => Promise<Response> | Response | undefined;
}) {
  const writes: Array<{ method: string; pathname: string; body?: unknown }> = [];
  let resolveCount = 0;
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
          title: '名单同步赛',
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
      if (options.onListParticipants) return options.onListParticipants();
      return Response.json({ code: 'OK', data: options.baseline });
    }
    if (pathname === '/api/admin/contests/users/resolve' && request.method === 'POST') {
      resolveCount += 1;
      const body = (await request.json()) as { usernames?: string[]; student_nos?: string[] };
      const data = buildBackendResolveResponse(body, options.directory);
      if (options.onResolve) return options.onResolve(body, data);
      return Response.json({ code: 'OK', data });
    }
    if (
      (pathname === '/api/admin/contests/4' && request.method === 'PUT') ||
      (pathname === '/api/admin/contests/4/participants' && request.method === 'POST') ||
      (pathname === '/api/admin/contests/4/participants/batch-remove' &&
        request.method === 'POST') ||
      (pathname.startsWith('/api/admin/contests/4/participants/') && request.method === 'DELETE')
    ) {
      const body = request.method === 'DELETE' ? undefined : await request.json();
      writes.push({ method: request.method, pathname, body });
      if (options.onWrite) {
        const custom = await options.onWrite(request.method, pathname, body);
        if (custom) return custom;
      }
      return Response.json({ code: 'OK', data: null });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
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
  await router.push(options.path);
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'editor',
    nickname: 'Editor',
    password_initialized: true,
    roles: [],
    perms: ['contest:create', 'contest:update:all'],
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

  const rosterInput = await vi.waitFor(() => {
    const el = container.querySelector<HTMLTextAreaElement>('#contest-roster');
    if (!el) throw new Error('Missing #contest-roster');
    return el;
  });
  return {
    container,
    rosterInput,
    notice,
    writes,
    getResolveCount: () => resolveCount,
  };
}

function findRosterCardCheckbox(container: HTMLElement, username: string): HTMLInputElement {
  const card = [...container.querySelectorAll('label')].find(
    (el) => el.querySelector('strong')?.textContent?.trim() === username,
  );
  const input = card?.querySelector<HTMLInputElement>('input[type="checkbox"]');
  if (!input) throw new Error(`Missing checkbox for ${username}`);
  return input;
}

it('normalizes usernames using backend-isomorphic ASCII lowercase without Unicode folding', () => {
  const kate: RosterUserFixture = {
    user_id: 30,
    username: 'kate',
    nickname: 'Kate',
    student_no: 'SN01',
    is_disabled: false,
    is_expired: false,
  };
  expect(normalizeAsciiUsername('KATE')).toBe('kate');
  expect(normalizeAsciiUsername('  kate  ')).toBe('kate');
  expect(normalizeAsciiUsername('\u212Aate')).toBe('\u212Aate');
  expect(matchUsersForToken('\u212Aate', [kate])).toEqual([]);
  expect(matchUsersForToken('KATE', [kate])).toEqual([30]);
  expect(matchUsersForToken('  kate  ', [kate])).toEqual([30]);
  expect(matchUsersForToken('SN01', [kate])).toEqual([30]);
  expect(matchUsersForToken('sn01', [kate])).toEqual([]);
});

it('prefills existing usernames, allows untouched non-roster save, blocks dirty save, syncs user_id diff, and handles empty clear locally', async () => {
  const alice: RosterUserFixture = {
    user_id: 11,
    username: 'alice_01',
    nickname: '爱丽丝',
    student_no: '20220001',
    is_disabled: false,
    is_expired: false,
  };
  const bob: RosterUserFixture = {
    user_id: 12,
    username: 'bob_02',
    nickname: '鲍勃',
    student_no: '20220002',
    is_disabled: false,
    is_expired: false,
  };
  const charlie: RosterUserFixture = {
    user_id: 13,
    username: 'charlie_03',
    nickname: '查理',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };

  const { container, rosterInput, notice, writes, getResolveCount } = await mountRosterContest({
    path: '/4',
    baseline: [alice, bob],
    directory: [alice, bob, charlie],
  });

  expect(rosterInput.value).toBe('alice_01\nbob_02');
  expect(container.textContent).toContain('目标 2 人');
  expect(container.textContent).toContain('（无变更）');

  // 1) Untouched roster: editing title only saves core without participant calls
  const titleInput = container.querySelector<HTMLInputElement>('#contest-title')!;
  titleInput.value = '名单同步赛-改标题';
  titleInput.dispatchEvent(new Event('input'));
  const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '保存',
  )!;
  saveBtn.click();
  await vi.waitFor(() => expect(writes.some((w) => w.method === 'PUT')).toBe(true));
  expect(writes.filter((w) => w.pathname.includes('/participants'))).toHaveLength(0);
  writes.length = 0;

  // Wait for post-save reload to remount the live roster textarea
  const liveRosterInput = await vi.waitFor(() => {
    const el = container.querySelector<HTMLTextAreaElement>('#contest-roster');
    if (!el || el === rosterInput) throw new Error('Waiting for reloaded #contest-roster');
    return el;
  });
  const liveSaveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '保存',
  )!;

  // 2) Unresolved textarea edit blocks save and focuses #contest-roster
  liveRosterInput.value = '20220001\ncharlie_03\ntypo_missing';
  liveRosterInput.dispatchEvent(new Event('input'));
  await vi.waitFor(() => expect(container.textContent).toContain('左侧名单有未解析的改动'));
  notice.mockClear();
  liveSaveBtn.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'warn',
        summary: expect.stringContaining('未解析的改动'),
      }),
    ),
  );
  expect(writes).toHaveLength(0);
  expect(document.activeElement).toBe(liveRosterInput);

  // 3) Resolve full-target: alice kept via student_no (zero diff), charlie added, bob marked 待移除, typo_missing warned
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('+新增 1'));
  expect(container.textContent).toContain('-将移除 1');
  expect(container.textContent).toContain('待新增');
  expect(container.textContent).toContain('待移除');
  expect(container.textContent).toContain('typo_missing');
  expect(container.textContent).toContain('保存还将移除 1 名原有名单成员');

  // 4) Save submits ONLY user_id 13 addition and user_id 12 batch-removal (NOT 11!)
  liveSaveBtn.click();
  await vi.waitFor(() =>
    expect(
      writes.some(
        (w) =>
          w.method === 'POST' && w.pathname === '/api/admin/contests/4/participants/batch-remove',
      ),
    ).toBe(true),
  );
  expect(writes).toContainEqual({
    method: 'POST',
    pathname: '/api/admin/contests/4/participants',
    body: { user_ids: [13] },
  });
  expect(writes).toContainEqual({
    method: 'POST',
    pathname: '/api/admin/contests/4/participants/batch-remove',
    body: { user_ids: [12] },
  });
  expect(writes.some((w) => w.method === 'DELETE')).toBe(false);

  // Wait for post-save reload before clearing textarea
  const reloadedRosterInput = await vi.waitFor(() => {
    const el = container.querySelector<HTMLTextAreaElement>('#contest-roster');
    if (!el || el === liveRosterInput) throw new Error('Waiting for post-diff #contest-roster');
    return el;
  });

  // 5) Clearing textarea and clicking resolve performs local clear without API call, keeping baseline cards as 待移除
  const beforeClearCalls = getResolveCount();
  reloadedRosterInput.value = '   \n  ';
  reloadedRosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('-将移除 2'));
  expect(getResolveCount()).toBe(beforeClearCalls);
  expect(container.textContent).toContain('alice_01');
  expect(container.textContent).toContain('bob_02');

  // Reset restores baseline usernames and clears 待移除
  container.querySelector<HTMLButtonElement>('button[aria-label="重置名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('（无变更）'));
  expect(reloadedRosterInput.value).toBe('alice_01\nbob_02');
});

it('discards stale, out-of-order, chunk-failed, and post-reset in-flight resolve responses', async () => {
  const baselineUser: RosterUserFixture = {
    user_id: 1,
    username: 'base_user',
    nickname: '基线',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };
  const userA: RosterUserFixture = {
    user_id: 2,
    username: 'stu_a',
    nickname: 'A同学',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };
  const userB: RosterUserFixture = {
    user_id: 3,
    username: 'stu_b',
    nickname: 'B同学',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };

  type PendingReq = {
    body: { usernames?: string[]; student_nos?: string[] };
    resolve: (res: Response) => void;
    reject: (err: Error) => void;
  };
  const pending: PendingReq[] = [];
  const { container, rosterInput } = await mountRosterContest({
    path: '/4',
    baseline: [baselineUser],
    directory: [baselineUser, userA, userB],
    onResolve: (body) =>
      new Promise<Response>((resolve, reject) => {
        pending.push({ body, resolve, reject });
      }),
  });

  // 1) Start resolve A, edit to B before A returns, release A -> A must be discarded & B stays dirty
  rosterInput.value = 'stu_a';
  rosterInput.dispatchEvent(new Event('input'));
  const resolveBtn = container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')!;
  resolveBtn.click();
  await vi.waitFor(() => expect(pending).toHaveLength(1));

  rosterInput.value = 'stu_b';
  rosterInput.dispatchEvent(new Event('input'));
  await vi.waitFor(() => expect(resolveBtn.disabled).toBe(false));

  // Start resolve B while A is still in flight; release B first then late A (out-of-order)
  resolveBtn.click();
  await vi.waitFor(() => expect(pending).toHaveLength(2));

  const reqA = pending[0]!;
  const reqB = pending[1]!;
  reqB.resolve(
    Response.json({
      code: 'OK',
      data: buildBackendResolveResponse(reqB.body, [baselineUser, userA, userB]),
    }),
  );
  await vi.waitFor(() => expect(container.textContent).toContain('stu_b'));
  expect(container.textContent).not.toContain('左侧名单有未解析的改动');

  // Now release stale reqA: must NOT overwrite confirmed B or add stu_a
  reqA.resolve(
    Response.json({
      code: 'OK',
      data: buildBackendResolveResponse(reqA.body, [baselineUser, userA, userB]),
    }),
  );
  await new Promise((r) => setTimeout(r, 20));
  expect(container.textContent).toContain('stu_b');
  expect(container.textContent).not.toContain('stu_a');

  // 2) Start resolve A, edit to B without clicking resolve again, release A -> discarded, B stays dirty
  pending.length = 0;
  rosterInput.value = 'stu_a';
  rosterInput.dispatchEvent(new Event('input'));
  resolveBtn.click();
  await vi.waitFor(() => expect(pending).toHaveLength(1));
  rosterInput.value = 'base_user\nstu_b';
  rosterInput.dispatchEvent(new Event('input'));
  pending[0]!.resolve(
    Response.json({
      code: 'OK',
      data: buildBackendResolveResponse(pending[0]!.body, [baselineUser, userA, userB]),
    }),
  );
  await new Promise((r) => setTimeout(r, 20));
  expect(container.textContent).toContain('左侧名单有未解析的改动');
  expect(container.textContent).not.toContain('stu_a');

  // 3) Reset while resolve is in flight invalidates late response
  pending.length = 0;
  rosterInput.value = 'stu_a';
  rosterInput.dispatchEvent(new Event('input'));
  resolveBtn.click();
  await vi.waitFor(() => expect(pending).toHaveLength(1));
  container.querySelector<HTMLButtonElement>('button[aria-label="重置名单"]')?.click();
  await vi.waitFor(() => expect(rosterInput.value).toBe('base_user'));
  pending[0]!.resolve(
    Response.json({
      code: 'OK',
      data: buildBackendResolveResponse(pending[0]!.body, [baselineUser, userA, userB]),
    }),
  );
  await new Promise((r) => setTimeout(r, 20));
  expect(container.textContent).not.toContain('stu_a');
  expect(container.textContent).toContain('（无变更）');

  // 4) Second-chunk failure (>500 tokens) leaves confirmed target unchanged and keeps dirty
  pending.length = 0;
  const manyTokens = Array.from({ length: 505 }, (_, i) => `bulk_${i}`).join('\n');
  rosterInput.value = manyTokens;
  rosterInput.dispatchEvent(new Event('input'));
  resolveBtn.click();
  await vi.waitFor(() => expect(pending).toHaveLength(1));
  expect(pending[0]!.body.usernames).toHaveLength(500);
  pending[0]!.resolve(
    Response.json({
      code: 'OK',
      data: { matched: [userA], unmatched_usernames: [], unmatched_student_nos: [] },
    }),
  );
  await vi.waitFor(() => expect(pending).toHaveLength(2));
  expect(pending[1]!.body.usernames).toHaveLength(5);
  pending[1]!.reject(new Error('network down'));
  await new Promise((r) => setTimeout(r, 20));
  expect(container.textContent).toContain('左侧名单有未解析的改动');
  expect(container.textContent).not.toContain('stu_a');
});

it('preserves exact user_id set under cross-column collision (A.username == B.student_no) and Unicode lookalike tokens', async () => {
  const userA: RosterUserFixture = {
    user_id: 31,
    username: '20220001',
    nickname: '用户A',
    student_no: 'SA001',
    is_disabled: false,
    is_expired: false,
  };
  const userB: RosterUserFixture = {
    user_id: 32,
    username: 'bob_b',
    nickname: '用户B',
    student_no: '20220001',
    is_disabled: false,
    is_expired: false,
  };
  const kate: RosterUserFixture = {
    user_id: 33,
    username: 'kate',
    nickname: '凯特',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };

  const { container, rosterInput } = await mountRosterContest({
    path: '/4',
    baseline: [userA, userB, kate],
    directory: [userA, userB, kate],
  });

  // 1) Single token '20220001' resolves to BOTH userA (username) and userB (student_no); '\u212Aate' is unmatched (does NOT match kate)
  rosterInput.value = '20220001\n\u212Aate';
  rosterInput.dispatchEvent(new Event('input'));
  const resolveBtn = container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')!;
  resolveBtn.click();
  await vi.waitFor(() => expect(container.textContent).toContain('目标 2 人'));
  expect(container.textContent).toContain('\u212Aate');
  expect(findRosterCardCheckbox(container, '20220001').checked).toBe(true);
  expect(findRosterCardCheckbox(container, 'bob_b').checked).toBe(true);
  expect(findRosterCardCheckbox(container, 'kate').checked).toBe(false);

  // Re-checking kate MUST append 'kate' (not fooled by '\u212Aate') and keep '\u212Aate' intact
  findRosterCardCheckbox(container, 'kate').click();
  await vi.waitFor(() => expect(rosterInput.value.split('\n')).toContain('kate'));
  expect(findRosterCardCheckbox(container, 'kate').checked).toBe(true);
  expect(rosterInput.value.split('\n')).toContain('\u212Aate');

  // 2) Uncheck A (20220001): removes colliding token '20220001' and rewrites B to 'bob_b' so B stays selected
  findRosterCardCheckbox(container, '20220001').click();
  await vi.waitFor(() => expect(rosterInput.value.split('\n')).toContain('bob_b'));
  expect(findRosterCardCheckbox(container, '20220001').checked).toBe(false);
  expect(findRosterCardCheckbox(container, 'bob_b').checked).toBe(true);
  expect(rosterInput.value.split('\n')).not.toContain('20220001');

  // Re-resolving rewritten textarea MUST reproduce exact set {32, 33}
  resolveBtn.click();
  await vi.waitFor(() => expect(container.textContent).toContain('目标 2 人'));
  expect(findRosterCardCheckbox(container, '20220001').checked).toBe(false);
  expect(findRosterCardCheckbox(container, 'bob_b').checked).toBe(true);
  expect(findRosterCardCheckbox(container, 'kate').checked).toBe(true);

  // 3) Re-check A -> prefers unambiguous 'SA001'; then uncheck B -> leaves 'SA001' + 'kate', re-resolve yields {31, 33}
  findRosterCardCheckbox(container, '20220001').click();
  await vi.waitFor(() => expect(rosterInput.value.split('\n')).toContain('SA001'));
  expect(findRosterCardCheckbox(container, '20220001').checked).toBe(true);

  findRosterCardCheckbox(container, 'bob_b').click();
  await vi.waitFor(() => expect(rosterInput.value.split('\n')).not.toContain('bob_b'));
  expect(findRosterCardCheckbox(container, 'bob_b').checked).toBe(false);
  expect(rosterInput.value.split('\n')).toContain('SA001');

  resolveBtn.click();
  await vi.waitFor(() => expect(container.textContent).toContain('目标 2 人'));
  expect(findRosterCardCheckbox(container, '20220001').checked).toBe(true);
  expect(findRosterCardCheckbox(container, 'bob_b').checked).toBe(false);
  expect(findRosterCardCheckbox(container, 'kate').checked).toBe(true);
});

it('blocks ambiguous checkbox toggle when cross-column collision has no lossless identifier', async () => {
  const userA: RosterUserFixture = {
    user_id: 41,
    username: '20220099',
    nickname: '无学号A',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };
  const userB: RosterUserFixture = {
    user_id: 42,
    username: 'bob_99',
    nickname: '学号冲突B',
    student_no: '20220099',
    is_disabled: false,
    is_expired: false,
  };

  const { container, rosterInput, notice } = await mountRosterContest({
    path: '/4',
    baseline: [userA, userB],
    directory: [userA, userB],
  });

  rosterInput.value = '20220099';
  rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('目标 2 人'));

  // Trying to uncheck B while keeping A (who has no distinct student_no) cannot be losslessly represented -> blocked with warn
  notice.mockClear();
  findRosterCardCheckbox(container, 'bob_99').click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'warn',
        summary: expect.stringContaining('跨列冲突'),
      }),
    ),
  );
  expect(findRosterCardCheckbox(container, 'bob_99').checked).toBe(true);
  expect(findRosterCardCheckbox(container, '20220099').checked).toBe(true);
  expect(rosterInput.value).toBe('20220099');

  // Unchecking A IS lossless (rewrites to bob_99)
  findRosterCardCheckbox(container, '20220099').click();
  await vi.waitFor(() => expect(rosterInput.value).toBe('bob_99'));
  expect(findRosterCardCheckbox(container, '20220099').checked).toBe(false);

  // Unchecking B leaves empty roster; trying to re-check A alone while B is unchecked MUST be blocked
  findRosterCardCheckbox(container, 'bob_99').click();
  await vi.waitFor(() => expect(rosterInput.value).toBe(''));
  notice.mockClear();
  findRosterCardCheckbox(container, '20220099').click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'warn',
        summary: expect.stringContaining('冲突'),
      }),
    ),
  );
  expect(findRosterCardCheckbox(container, '20220099').checked).toBe(false);
  expect(rosterInput.value).toBe('');
});

it('uses neutral copy-mode roster wording without misleading removal badges', async () => {
  const alice: RosterUserFixture = {
    user_id: 11,
    username: 'alice_01',
    nickname: '爱丽丝',
    student_no: '20220001',
    is_disabled: false,
    is_expired: false,
  };
  const bob: RosterUserFixture = {
    user_id: 12,
    username: 'bob_02',
    nickname: '鲍勃',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };

  const { container, rosterInput } = await mountRosterContest({
    path: '/?copy=4',
    baseline: [alice, bob],
    directory: [alice, bob],
  });

  expect(rosterInput.value).toBe('alice_01\nbob_02');
  expect(container.textContent).toContain('已选 2 / 共 2 人');
  expect(container.textContent).not.toContain('将移除');
  expect(container.textContent).not.toContain('待移除');

  findRosterCardCheckbox(container, 'bob_02').click();
  await vi.waitFor(() => expect(container.textContent).toContain('已选 1 / 共 2 人'));
  expect(rosterInput.value).toBe('alice_01');
  expect(container.textContent).not.toContain('待移除');
  expect(container.textContent).not.toContain('左侧名单有未解析的改动');
});

it('does not resurrect manually deleted users on dirty checkbox toggle and keeps save blocked when old text is restored', async () => {
  const alice: RosterUserFixture = {
    user_id: 1,
    username: 'alice',
    nickname: '爱丽丝',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };
  const bobby: RosterUserFixture = {
    user_id: 2,
    username: 'bobby',
    nickname: '鲍比',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };

  const { container, rosterInput, notice, writes } = await mountRosterContest({
    path: '/4',
    baseline: [alice, bobby],
    directory: [alice, bobby],
  });

  expect(rosterInput.value).toBe('alice\nbobby');

  // 1) Manually delete alice from left textarea (dirty), then uncheck bobby on right
  rosterInput.value = 'bobby';
  rosterInput.dispatchEvent(new Event('input'));
  await vi.waitFor(() => expect(container.textContent).toContain('左侧名单有未解析的改动'));

  findRosterCardCheckbox(container, 'bobby').click();
  await vi.waitFor(() => expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(false));
  // alice must NOT be resurrected into the textarea!
  expect(rosterInput.value).toBe('');
  expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);

  // 2) Restore text back to 'alice\nbobby': signature matches initial baseline, yet bobby is unchecked -> MUST stay dirty & block Save!
  rosterInput.value = 'alice\nbobby';
  rosterInput.dispatchEvent(new Event('input'));
  await new Promise((r) => setTimeout(r, 20));
  expect(container.textContent).toContain('左侧名单有未解析的改动');

  const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '保存',
  )!;
  notice.mockClear();
  saveBtn.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'warn',
        summary: expect.stringContaining('未解析的改动'),
      }),
    ),
  );
  expect(writes).toHaveLength(0);
  expect(document.activeElement).toBe(rosterInput);

  // 3) Re-resolving 'alice\nbobby' restores both users with 0 diff and unlocks clean state
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('（无变更）'));
  expect(container.textContent).not.toContain('左侧名单有未解析的改动');
  expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
  expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
});

it('detects off-contest cross-column collisions via server verification, handles rewrite collision, failure, and late responses', async () => {
  const aliceWithSafeNo: RosterUserFixture = {
    user_id: 1,
    username: 'alice',
    nickname: '爱丽丝',
    student_no: 'S_ALICE_SAFE',
    is_disabled: false,
    is_expired: false,
  };
  const bobby: RosterUserFixture = {
    user_id: 2,
    username: 'bobby',
    nickname: '鲍比',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };
  // Off-contest user carol has student_no === 'alice'!
  const offContestCarol: RosterUserFixture = {
    user_id: 3,
    username: 'carol',
    nickname: '库外卡罗尔',
    student_no: 'alice',
    is_disabled: false,
    is_expired: false,
  };

  // Subcase A: alice has a safe non-colliding student_no -> unchecking bobby rewrites 'alice' to 'S_ALICE_SAFE'
  {
    const { container, rosterInput } = await mountRosterContest({
      path: '/4',
      baseline: [aliceWithSafeNo, bobby],
      directory: [aliceWithSafeNo, bobby, offContestCarol],
    });
    findRosterCardCheckbox(container, 'bobby').click();
    await vi.waitFor(() => expect(rosterInput.value).toBe('S_ALICE_SAFE'));
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(false);
    expect(container.textContent).not.toContain('左侧名单有未解析的改动');
    // Re-resolving rewritten textarea produces exact {1} (never pulls in carol!)
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
    await vi.waitFor(() => expect(container.textContent).toContain('目标 1 人'));
    expect(container.textContent).not.toContain('carol');
    expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(false);
    app?.unmount();
    root?.remove();
  }

  // Subcase B: rewritten candidate ALSO collides with off-contest dave -> blocked + DOM checkbox snaps back
  {
    const aliceCollidingNo: RosterUserFixture = {
      user_id: 1,
      username: 'alice',
      nickname: '爱丽丝',
      student_no: 'S_COLLIDE',
      is_disabled: false,
      is_expired: false,
    };
    const offContestDave: RosterUserFixture = {
      user_id: 4,
      username: 's_collide',
      nickname: '库外戴夫',
      student_no: null,
      is_disabled: false,
      is_expired: false,
    };
    const { container, rosterInput, notice } = await mountRosterContest({
      path: '/4',
      baseline: [aliceCollidingNo, bobby],
      directory: [aliceCollidingNo, bobby, offContestCarol, offContestDave],
    });
    notice.mockClear();
    findRosterCardCheckbox(container, 'bobby').click();
    await vi.waitFor(() =>
      expect(notice).toHaveBeenCalledWith(
        expect.objectContaining({
          severity: 'warn',
          summary: expect.stringContaining('跨列冲突'),
        }),
      ),
    );
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
    expect(rosterInput.value).toBe('alice\nbobby');
    app?.unmount();
    root?.remove();
  }

  // Subcase C: verification request fails -> error surfaced, DOM checkbox snaps back, state unchanged
  {
    const { container, rosterInput, notice } = await mountRosterContest({
      path: '/4',
      baseline: [aliceWithSafeNo, bobby],
      directory: [aliceWithSafeNo, bobby, offContestCarol],
      onResolve: () => Promise.reject(new Error('resolve offline')),
    });
    notice.mockClear();
    findRosterCardCheckbox(container, 'bobby').click();
    await vi.waitFor(() =>
      expect(notice).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error' })),
    );
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    expect(rosterInput.value).toBe('alice\nbobby');
    app?.unmount();
    root?.remove();
  }

  // Subcase D: late verification response after user edits textarea -> discarded cleanly, dirty preserved
  {
    const pending: Array<{
      body: { usernames?: string[]; student_nos?: string[] };
      resolve: (res: Response) => void;
    }> = [];
    const { container, rosterInput } = await mountRosterContest({
      path: '/4',
      baseline: [aliceWithSafeNo, bobby],
      directory: [aliceWithSafeNo, bobby, offContestCarol],
      onResolve: (body) =>
        new Promise<Response>((resolve) => {
          pending.push({ body, resolve });
        }),
    });
    findRosterCardCheckbox(container, 'bobby').click();
    await vi.waitFor(() => expect(pending).toHaveLength(1));

    // User edits textarea while checkbox verification is in flight
    rosterInput.value = 'alice\nbobby\nmanual_edit';
    rosterInput.dispatchEvent(new Event('input'));
    await vi.waitFor(() => expect(container.textContent).toContain('左侧名单有未解析的改动'));

    // Release late verification response: must NOT overwrite manual_edit or uncheck bobby or clear dirty
    pending[0]!.resolve(
      Response.json({
        code: 'OK',
        data: buildBackendResolveResponse(pending[0]!.body, [
          aliceWithSafeNo,
          bobby,
          offContestCarol,
        ]),
      }),
    );
    await new Promise((r) => setTimeout(r, 20));
    expect(rosterInput.value).toBe('alice\nbobby\nmanual_edit');
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    expect(container.textContent).toContain('左侧名单有未解析的改动');
  }
});

it('serializes rapid clean checkbox toggles under delayed verification and snaps DOM back on failure, reset, or superseding resolve', async () => {
  const alice: RosterUserFixture = {
    user_id: 1,
    username: 'alice',
    nickname: '爱丽丝',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };
  const bobby: RosterUserFixture = {
    user_id: 2,
    username: 'bobby',
    nickname: '鲍比',
    student_no: null,
    is_disabled: false,
    is_expired: false,
  };

  type DeferredResolve = {
    body: { usernames?: string[]; student_nos?: string[] };
    resolve: (res: Response) => void;
    reject: (err: Error) => void;
  };

  // Subcase A: Consecutive uncheck of alice then bobby while first verification is delayed -> BOTH removed consistently & saved
  {
    const pending: DeferredResolve[] = [];
    const { container, rosterInput, writes } = await mountRosterContest({
      path: '/4',
      baseline: [alice, bobby],
      directory: [alice, bobby],
      onResolve: (body) =>
        new Promise<Response>((resolve, reject) => {
          pending.push({ body, resolve, reject });
        }),
    });

    findRosterCardCheckbox(container, 'alice').click();
    await vi.waitFor(() => expect(pending).toHaveLength(1));
    // Click bobby before alice verification settles
    findRosterCardCheckbox(container, 'bobby').click();
    // Serialized queue reuses the first verification batch (no redundant parallel duplicate request!)
    expect(pending).toHaveLength(1);

    pending[0]!.resolve(
      Response.json({
        code: 'OK',
        data: buildBackendResolveResponse(pending[0]!.body, [alice, bobby]),
      }),
    );

    await vi.waitFor(() => expect(container.textContent).toContain('-将移除 2'));
    expect(container.textContent).toContain('目标 0 人');
    expect(rosterInput.value).toBe('');
    expect(findRosterCardCheckbox(container, 'alice').checked).toBe(false);
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(false);
    expect(container.textContent).not.toContain('左侧名单有未解析的改动');

    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();
    await vi.waitFor(() =>
      expect(writes).toContainEqual({
        method: 'POST',
        pathname: '/api/admin/contests/4/participants/batch-remove',
        body: { user_ids: [1, 2] },
      }),
    );
    expect(writes.some((w) => w.method === 'DELETE')).toBe(false);
    app?.unmount();
    root?.remove();
  }

  // Subcase B: Rapid reverse toggle on the SAME user (alice: false -> true) under delayed verification -> both stay selected with 0 diff
  {
    const pending: DeferredResolve[] = [];
    const { container, rosterInput, writes } = await mountRosterContest({
      path: '/4',
      baseline: [alice, bobby],
      directory: [alice, bobby],
      onResolve: (body) =>
        new Promise<Response>((resolve, reject) => {
          pending.push({ body, resolve, reject });
        }),
    });

    findRosterCardCheckbox(container, 'alice').click();
    await vi.waitFor(() => expect(pending).toHaveLength(1));
    findRosterCardCheckbox(container, 'alice').click();

    pending[0]!.resolve(
      Response.json({
        code: 'OK',
        data: buildBackendResolveResponse(pending[0]!.body, [alice, bobby]),
      }),
    );

    await vi.waitFor(() => {
      const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
        (btn) => btn.textContent?.trim() === '保存',
      )!;
      expect(saveBtn.disabled).toBe(false);
    });
    expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    expect(rosterInput.value.split('\n').sort()).toEqual(['alice', 'bobby']);
    expect(container.textContent).toContain('目标 2 人');
    expect(container.textContent).toContain('（无变更）');

    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();
    await new Promise((r) => setTimeout(r, 20));
    expect(writes).toHaveLength(0);
    app?.unmount();
    root?.remove();
  }

  // Subcase C: Consecutive uncheck of alice then bobby, first request FAILS -> BOTH DOM checkboxes snap back to checked & state unchanged
  {
    const pending: DeferredResolve[] = [];
    const { container, rosterInput, notice } = await mountRosterContest({
      path: '/4',
      baseline: [alice, bobby],
      directory: [alice, bobby],
      onResolve: (body) =>
        new Promise<Response>((resolve, reject) => {
          pending.push({ body, resolve, reject });
        }),
    });

    notice.mockClear();
    findRosterCardCheckbox(container, 'alice').click();
    await vi.waitFor(() => expect(pending).toHaveLength(1));
    findRosterCardCheckbox(container, 'bobby').click();

    pending[0]!.reject(new Error('temporary outage'));
    await vi.waitFor(() =>
      expect(notice).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error' })),
    );
    await vi.waitFor(() => {
      expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
      expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    });
    expect(rosterInput.value).toBe('alice\nbobby');
    expect(container.textContent).toContain('（无变更）');
    app?.unmount();
    root?.remove();
  }

  // Subcase D: Reset during delayed consecutive unchecks snaps both checkboxes back and discards late response
  {
    const pending: DeferredResolve[] = [];
    const { container, rosterInput } = await mountRosterContest({
      path: '/4',
      baseline: [alice, bobby],
      directory: [alice, bobby],
      onResolve: (body) =>
        new Promise<Response>((resolve, reject) => {
          pending.push({ body, resolve, reject });
        }),
    });

    findRosterCardCheckbox(container, 'alice').click();
    await vi.waitFor(() => expect(pending).toHaveLength(1));
    findRosterCardCheckbox(container, 'bobby').click();

    container.querySelector<HTMLButtonElement>('button[aria-label="重置名单"]')?.click();
    await vi.waitFor(() => {
      expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
      expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    });

    // Late response must not mutate reset state
    pending[0]!.resolve(
      Response.json({
        code: 'OK',
        data: buildBackendResolveResponse(pending[0]!.body, [alice, bobby]),
      }),
    );
    await new Promise((r) => setTimeout(r, 20));
    expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    expect(rosterInput.value).toBe('alice\nbobby');
    expect(container.textContent).toContain('（无变更）');
    app?.unmount();
    root?.remove();
  }

  // Subcase E: Starting a new resolve while checkbox verification is in flight snaps checkbox back and late checkbox response cannot clear new resolve's busy state
  {
    const pending: DeferredResolve[] = [];
    const { container, rosterInput } = await mountRosterContest({
      path: '/4',
      baseline: [alice, bobby],
      directory: [alice, bobby],
      onResolve: (body) =>
        new Promise<Response>((resolve, reject) => {
          pending.push({ body, resolve, reject });
        }),
    });

    findRosterCardCheckbox(container, 'alice').click();
    await vi.waitFor(() => expect(pending).toHaveLength(1));

    // User clicks Resolve (e.g. after editing to 'bobby') while checkbox verify is still pending
    rosterInput.value = 'bobby';
    rosterInput.dispatchEvent(new Event('input'));
    const resolveBtn = container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')!;
    resolveBtn.click();
    await vi.waitFor(() => expect(pending).toHaveLength(2));
    // Uncommitted alice checkbox snapped back while new resolve is busy
    expect(findRosterCardCheckbox(container, 'alice').checked).toBe(true);
    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    expect(saveBtn.disabled).toBe(true);

    // Release stale checkbox verification first: must NOT clear new resolve's busy state!
    pending[0]!.resolve(
      Response.json({
        code: 'OK',
        data: buildBackendResolveResponse(pending[0]!.body, [alice, bobby]),
      }),
    );
    await new Promise((r) => setTimeout(r, 20));
    expect(saveBtn.disabled).toBe(true);

    // Release new resolve for 'bobby' -> commits cleanly
    pending[1]!.resolve(
      Response.json({
        code: 'OK',
        data: buildBackendResolveResponse(pending[1]!.body, [alice, bobby]),
      }),
    );
    await vi.waitFor(() => expect(saveBtn.disabled).toBe(false));
    expect(findRosterCardCheckbox(container, 'alice').checked).toBe(false);
    expect(findRosterCardCheckbox(container, 'bobby').checked).toBe(true);
    expect(rosterInput.value).toBe('bobby');
    expect(container.textContent).toContain('-将移除 1');
  }
});

function makeUsers(startId: number, count: number, prefix: string): RosterUserFixture[] {
  return Array.from({ length: count }, (_, index) => ({
    user_id: startId + index,
    username: `${prefix}_${startId + index}`,
    nickname: `${prefix}${startId + index}`,
    student_no: null,
    is_disabled: false,
    is_expired: false,
  }));
}

it('chunks >1000 additions and batch removals, locks roster while saving, and reports consolidated request coverage', async () => {
  const baseline = makeUsers(1, 1250, 'old');
  const additions = makeUsers(2001, 1150, 'new');
  const directory = [...baseline, ...additions];
  const serverRoster = new Map(baseline.map((u) => [u.user_id, u]));
  const directoryMap = new Map(directory.map((u) => [u.user_id, u]));
  let releaseFirstAdd!: () => void;
  let firstAddStarted = false;

  const { container, rosterInput, notice, writes } = await mountRosterContest({
    path: '/4',
    baseline,
    directory,
    onListParticipants: () => Response.json({ code: 'OK', data: [...serverRoster.values()] }),
    onWrite: async (method, pathname, body) => {
      if (pathname === '/api/admin/contests/4/participants' && method === 'POST') {
        const ids = (body as { user_ids: number[] }).user_ids;
        if (!firstAddStarted) {
          firstAddStarted = true;
          await new Promise<void>((resolve) => {
            releaseFirstAdd = resolve;
          });
        }
        for (const id of ids) {
          const user = directoryMap.get(id);
          if (user) serverRoster.set(id, user);
        }
      }
      if (pathname === '/api/admin/contests/4/participants/batch-remove' && method === 'POST') {
        const ids = (body as { user_ids: number[] }).user_ids;
        for (const id of ids) serverRoster.delete(id);
      }
      return Response.json({ code: 'OK', data: null });
    },
  });

  // Replace all 1250 baseline users with 1150 new users
  rosterInput.value = additions.map((u) => u.username).join('\n');
  rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('+新增 1150'));
  expect(container.textContent).toContain('-将移除 1250');

  notice.mockClear();
  const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '保存',
  )!;
  saveBtn.click();

  await vi.waitFor(() => expect(firstAddStarted).toBe(true));
  // Roster controls must be locked while save is in flight
  expect(rosterInput.disabled).toBe(true);
  expect(
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.disabled,
  ).toBe(true);
  expect(
    container.querySelector<HTMLButtonElement>('button[aria-label="重置名单"]')?.disabled,
  ).toBe(true);

  releaseFirstAdd();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'success',
        summary: '已确认添加请求覆盖 1150 人。已确认移除请求覆盖 1250 人。',
      }),
    ),
  );

  const addChunks = writes
    .filter((w) => w.pathname === '/api/admin/contests/4/participants')
    .map((w) => (w.body as { user_ids: number[] }).user_ids.length);
  const removeChunks = writes
    .filter((w) => w.pathname === '/api/admin/contests/4/participants/batch-remove')
    .map((w) => (w.body as { user_ids: number[] }).user_ids.length);
  expect(addChunks).toEqual([1000, 150]);
  expect(removeChunks).toEqual([1000, 250]);
  expect(writes.some((w) => w.method === 'DELETE')).toBe(false);
  expect([...serverRoster.keys()].sort((a, b) => a - b)).toEqual(additions.map((u) => u.user_id));
}, 20_000);

it('reconciles partial add-success/remove-failure across same-target retry, reverted-target retry, reread failure, and concurrent unrelated additions', async () => {
  const userA = makeUsers(1, 1, 'alice')[0]!;
  const userB = makeUsers(2, 1, 'bobby')[0]!;
  const userC = makeUsers(3, 1, 'carol')[0]!;
  const directory = [userA, userB, userC];

  // Subcase A: Add B succeeds, Remove A fails -> retry with SAME target [B] sends ONLY batch-remove([A])
  {
    const serverRoster = new Map([[userA.user_id, userA]]);
    let failFirstRemove = true;
    const { container, rosterInput, writes } = await mountRosterContest({
      path: '/4',
      baseline: [userA],
      directory,
      onListParticipants: () => Response.json({ code: 'OK', data: [...serverRoster.values()] }),
      onWrite: (method, pathname, body) => {
        if (pathname === '/api/admin/contests/4/participants' && method === 'POST') {
          for (const id of (body as { user_ids: number[] }).user_ids) {
            const u = directory.find((d) => d.user_id === id);
            if (u) serverRoster.set(id, u);
          }
          return Response.json({ code: 'OK', data: null });
        }
        if (pathname === '/api/admin/contests/4/participants/batch-remove' && method === 'POST') {
          if (failFirstRemove) {
            failFirstRemove = false;
            return new Response(
              JSON.stringify({ code: 'VALIDATION_FAILED', message: '拒绝移除', trace_id: 'r1' }),
              { status: 400, headers: { 'content-type': 'application/json' } },
            );
          }
          for (const id of (body as { user_ids: number[] }).user_ids) serverRoster.delete(id);
          return Response.json({ code: 'OK', data: null });
        }
        return undefined;
      },
    });

    rosterInput.value = userB.username;
    rosterInput.dispatchEvent(new Event('input'));
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
    await vi.waitFor(() => expect(container.textContent).toContain('+新增 1'));

    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();
    await vi.waitFor(() => expect(container.textContent).toContain('保存失败'));
    expect(container.textContent).toContain('已确认添加请求覆盖 1 人');
    expect([...serverRoster.keys()].sort()).toEqual([1, 2]);

    writes.length = 0;
    saveBtn.click();
    await vi.waitFor(() => expect([...serverRoster.keys()]).toEqual([2]));
    expect(writes).toEqual([
      {
        method: 'POST',
        pathname: '/api/admin/contests/4/participants/batch-remove',
        body: { user_ids: [1] },
      },
    ]);
    app?.unmount();
    root?.remove();
  }

  // Subcase B: Add B succeeds, Remove A fails, concurrent admin adds unrelated C, staff reverts target back to [A] -> removes B ONLY, preserves C!
  // Also tests reread failure blocking fake success before retry succeeds.
  {
    const serverRoster = new Map([[userA.user_id, userA]]);
    let failFirstRemove = true;
    let failNextList = false;
    const { container, rosterInput, writes } = await mountRosterContest({
      path: '/4',
      baseline: [userA],
      directory,
      onListParticipants: () => {
        if (failNextList) {
          failNextList = false;
          return new Response('Service Unavailable', { status: 503 });
        }
        return Response.json({ code: 'OK', data: [...serverRoster.values()] });
      },
      onWrite: (method, pathname, body) => {
        if (pathname === '/api/admin/contests/4/participants' && method === 'POST') {
          for (const id of (body as { user_ids: number[] }).user_ids) {
            const u = directory.find((d) => d.user_id === id);
            if (u) serverRoster.set(id, u);
          }
          return Response.json({ code: 'OK', data: null });
        }
        if (pathname === '/api/admin/contests/4/participants/batch-remove' && method === 'POST') {
          if (failFirstRemove) {
            failFirstRemove = false;
            return new Response(
              JSON.stringify({ code: 'VALIDATION_FAILED', message: '拒绝移除', trace_id: 'r2' }),
              { status: 400, headers: { 'content-type': 'application/json' } },
            );
          }
          for (const id of (body as { user_ids: number[] }).user_ids) serverRoster.delete(id);
          return Response.json({ code: 'OK', data: null });
        }
        return undefined;
      },
    });

    rosterInput.value = userB.username;
    rosterInput.dispatchEvent(new Event('input'));
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
    await vi.waitFor(() => expect(container.textContent).toContain('+新增 1'));

    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();
    await vi.waitFor(() => expect(container.textContent).toContain('保存失败'));

    // Concurrent admin adds unrelated userC directly on server
    serverRoster.set(userC.user_id, userC);

    // Staff reverts target back to [A]
    rosterInput.value = userA.username;
    rosterInput.dispatchEvent(new Event('input'));
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
    await vi.waitFor(() => {
      expect(findRosterCardCheckbox(container, userA.username).checked).toBe(true);
      expect(findRosterCardCheckbox(container, userB.username).checked).toBe(false);
      expect(saveBtn.disabled).toBe(false);
    });

    // Reread fails first -> must block fake success and send zero writes
    writes.length = 0;
    failNextList = true;
    saveBtn.click();
    await vi.waitFor(() => expect(container.textContent).toContain('保存未完成（结果待核对）'));
    expect(writes).toHaveLength(0);

    // Retry succeeds: removes ONLY userB, keeps userA and unrelated concurrent userC intact!
    saveBtn.click();
    await vi.waitFor(() => expect([...serverRoster.keys()].sort()).toEqual([1, 3]));
    expect(writes).toEqual([
      {
        method: 'POST',
        pathname: '/api/admin/contests/4/participants/batch-remove',
        body: { user_ids: [2] },
      },
    ]);
  }
});

it('classifies real HTTP 408 timeout JSON and 504 as pending verification vs HTTP 400 as failure with visible DOM summaries and zero resend on committed chunks', async () => {
  const baseline = makeUsers(1, 2300, 'u');

  // Subcase A: Real HTTP 408 ServiceUnavailable JSON on chunk 2 (server actually committed chunk 2!)
  {
    const serverRoster = new Map(baseline.map((u) => [u.user_id, u]));
    let removeCall = 0;
    const { container, rosterInput, notice, writes } = await mountRosterContest({
      path: '/4',
      baseline,
      directory: baseline,
      onListParticipants: () => Response.json({ code: 'OK', data: [...serverRoster.values()] }),
      onWrite: (method, pathname, body) => {
        if (pathname === '/api/admin/contests/4/participants/batch-remove' && method === 'POST') {
          removeCall += 1;
          const ids = (body as { user_ids: number[] }).user_ids;
          for (const id of ids) serverRoster.delete(id);
          if (removeCall === 2) {
            // Committed on server, but http.rs returns real HTTP 408 ServiceUnavailable JSON!
            return new Response(
              JSON.stringify({
                code: 'SERVICE_UNAVAILABLE',
                message: '请求处理超时',
                trace_id: 't408',
                data: null,
              }),
              { status: 408, headers: { 'content-type': 'application/json' } },
            );
          }
          return Response.json({ code: 'OK', data: null });
        }
        return undefined;
      },
    });

    rosterInput.value = '';
    rosterInput.dispatchEvent(new Event('input'));
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
    await vi.waitFor(() => expect(container.textContent).toContain('-将移除 2300'));

    notice.mockClear();
    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();

    await vi.waitFor(() => expect(container.textContent).toContain('保存未完成（结果待核对）'));
    const alertText = [...container.querySelectorAll('[role="alert"]')]
      .map((el) => el.textContent ?? '')
      .join(' ');
    expect(alertText).toContain('已确认移除请求覆盖 1000 人');
    expect(alertText).toContain('结果待核对');
    expect(alertText).toContain('未执行移除请求覆盖 300 人');
    // Chunk 3 (300) was NOT sent, and NO green success toast was emitted!
    expect(writes).toHaveLength(2);
    expect(
      notice.mock.calls.some(
        ([arg]) => (arg as { severity?: string } | undefined)?.severity === 'success',
      ),
    ).toBe(false);

    // Retry Save: re-reads server (sees chunks 1 & 2 already committed), sends ONLY chunk 3 (300) with ZERO resend of chunk 2!
    writes.length = 0;
    saveBtn.click();
    await vi.waitFor(() => expect(serverRoster.size).toBe(0));
    expect(writes).toHaveLength(1);
    expect((writes[0]!.body as { user_ids: number[] }).user_ids).toHaveLength(300);
    app?.unmount();
    root?.remove();
  }

  // Subcase B: Gateway HTTP 504 on chunk 2 (server actually committed chunk 2!) -> shows 结果待核对 & zero resend on retry
  {
    const serverRoster = new Map(baseline.map((u) => [u.user_id, u]));
    let removeCall = 0;
    const { container, rosterInput, notice, writes } = await mountRosterContest({
      path: '/4',
      baseline,
      directory: baseline,
      onListParticipants: () => Response.json({ code: 'OK', data: [...serverRoster.values()] }),
      onWrite: (method, pathname, body) => {
        if (pathname === '/api/admin/contests/4/participants/batch-remove' && method === 'POST') {
          removeCall += 1;
          const ids = (body as { user_ids: number[] }).user_ids;
          for (const id of ids) serverRoster.delete(id);
          if (removeCall === 2) {
            return new Response('Gateway Timeout', { status: 504 });
          }
          return Response.json({ code: 'OK', data: null });
        }
        return undefined;
      },
    });

    rosterInput.value = '';
    rosterInput.dispatchEvent(new Event('input'));
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
    await vi.waitFor(() => expect(container.textContent).toContain('-将移除 2300'));

    notice.mockClear();
    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();

    await vi.waitFor(() => expect(container.textContent).toContain('保存未完成（结果待核对）'));
    const alertText = [...container.querySelectorAll('[role="alert"]')]
      .map((el) => el.textContent ?? '')
      .join(' ');
    expect(alertText).toContain('已确认移除请求覆盖 1000 人');
    expect(alertText).toContain('结果待核对');
    expect(alertText).toContain('未执行移除请求覆盖 300 人');
    expect(writes).toHaveLength(2);
    expect(
      notice.mock.calls.some(
        ([arg]) => (arg as { severity?: string } | undefined)?.severity === 'success',
      ),
    ).toBe(false);

    writes.length = 0;
    saveBtn.click();
    await vi.waitFor(() => expect(serverRoster.size).toBe(0));
    expect(writes).toHaveLength(1);
    expect((writes[0]!.body as { user_ids: number[] }).user_ids).toHaveLength(300);
    app?.unmount();
    root?.remove();
  }

  // Subcase C: Uncommitted HTTP 400 rejection on chunk 2 -> shows 保存失败 & 失败： (NOT 结果待核对), excludes chunk 2, skips chunk 3
  {
    const serverRoster = new Map(baseline.map((u) => [u.user_id, u]));
    let removeCall = 0;
    const { container, rosterInput, notice, writes } = await mountRosterContest({
      path: '/4',
      baseline,
      directory: baseline,
      onListParticipants: () => Response.json({ code: 'OK', data: [...serverRoster.values()] }),
      onWrite: (method, pathname, body) => {
        if (pathname === '/api/admin/contests/4/participants/batch-remove' && method === 'POST') {
          removeCall += 1;
          const ids = (body as { user_ids: number[] }).user_ids;
          if (removeCall === 2) {
            return new Response(
              JSON.stringify({
                code: 'VALIDATION_FAILED',
                message: '待移除用户数量无效',
                trace_id: 't400',
                data: null,
              }),
              { status: 400, headers: { 'content-type': 'application/json' } },
            );
          }
          for (const id of ids) serverRoster.delete(id);
          return Response.json({ code: 'OK', data: null });
        }
        return undefined;
      },
    });

    rosterInput.value = '';
    rosterInput.dispatchEvent(new Event('input'));
    container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
    await vi.waitFor(() => expect(container.textContent).toContain('-将移除 2300'));

    notice.mockClear();
    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();

    await vi.waitFor(() => expect(container.textContent).toContain('保存失败'));
    const alertText = [...container.querySelectorAll('[role="alert"]')]
      .map((el) => el.textContent ?? '')
      .join(' ');
    expect(alertText).toContain('已确认移除请求覆盖 1000 人');
    expect(alertText).toContain('失败：');
    expect(alertText).not.toContain('结果待核对');
    expect(alertText).toContain('未执行移除请求覆盖 300 人');
    expect(writes).toHaveLength(2);
    expect(
      notice.mock.calls.some(
        ([arg]) => (arg as { severity?: string } | undefined)?.severity === 'success',
      ),
    ).toBe(false);
  }
}, 30_000);

it('blocks creating a fresh non-public contest when selected participants exceed 1000', async () => {
  const many = makeUsers(1, 1001, 'stu');
  let createCalls = 0;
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
    if (pathname === '/api/admin/contests/users/resolve' && request.method === 'POST') {
      const body = (await request.json()) as { usernames?: string[]; student_nos?: string[] };
      return Response.json({ code: 'OK', data: buildBackendResolveResponse(body, many) });
    }
    if (pathname === '/api/admin/contests' && request.method === 'POST') {
      createCalls += 1;
      return Response.json({ code: 'OK', data: { id: 99 } });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:contestId?', component: ContestForm }],
  });
  await router.push('/');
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
  const notice = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(container);

  const titleInput = await vi.waitFor(() => {
    const el = container.querySelector<HTMLInputElement>('#contest-title');
    if (!el) throw new Error('Missing #contest-title');
    return el;
  });
  titleInput.value = '超大规模赛';
  titleInput.dispatchEvent(new Event('input'));

  // Add problem 101 via lineup dialog
  container.querySelector<HTMLButtonElement>('#contest-lineup')?.click();
  const addButton = await vi.waitFor(() => {
    const btn = [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find(
      (item) => item.textContent?.includes('+ 添加题目'),
    );
    if (!btn) throw new Error('Missing add problem button');
    return btn;
  });
  addButton.click();
  const pickerRow = await vi.waitFor(() => {
    const dialogs = [...document.querySelectorAll('[role="dialog"]')];
    const picker = dialogs.find((el) => el.textContent?.includes('题目列表'));
    const row = [...(picker?.querySelectorAll('tbody tr') ?? [])].find((el) =>
      el.textContent?.includes('A+B'),
    );
    if (!row) throw new Error('Missing problem picker row');
    return { picker: picker!, row };
  });
  pickerRow.row.dispatchEvent(new MouseEvent('click', { bubbles: true }));
  [...pickerRow.picker.querySelectorAll<HTMLButtonElement>('button')]
    .find((btn) => btn.textContent?.trim() === '保存')
    ?.click();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('A+B'),
  );
  [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')]
    .find((btn) => btn.textContent?.trim() === '保存')
    ?.click();
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());

  // Switch accessMode to private via PrimeVue Select keyboard interaction (uses event.code)
  const combobox = container.querySelector<HTMLElement>('[role="combobox"][aria-label="比赛权限"]');
  if (!combobox) throw new Error('Missing access mode combobox');
  combobox.focus();
  combobox.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'ArrowDown', code: 'ArrowDown', bubbles: true }),
  );
  await vi.waitFor(() => expect(combobox.getAttribute('aria-expanded')).toBe('true'));
  combobox.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'ArrowDown', code: 'ArrowDown', bubbles: true }),
  );
  combobox.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }),
  );
  await vi.waitFor(() => expect(combobox.textContent).toContain('私有比赛'));

  const rosterInput = await vi.waitFor(() => {
    const el = container.querySelector<HTMLTextAreaElement>('#contest-roster');
    if (!el) throw new Error('Missing #contest-roster');
    return el;
  });
  rosterInput.value = many.map((u) => u.username).join('\n');
  rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('已选 1001 / 共 1001 人'));

  notice.mockClear();
  const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '保存',
  )!;
  saveBtn.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'error',
        summary: expect.stringContaining('1000 名参赛者'),
      }),
    ),
  );
  expect(createCalls).toBe(0);
  expect(document.activeElement).toBe(rosterInput);
}, 20_000);

it('reports honest request coverage for partial overlap, concurrent removal, and repeated retries without claiming exact row counts', async () => {
  const userA = makeUsers(1, 1, 'alice')[0]!;
  const userB = makeUsers(2, 1, 'bobby')[0]!;
  const userC = makeUsers(3, 1, 'carol')[0]!;
  const directory = [userA, userB, userC];
  // Baseline loaded as [A, B], then before save another admin already removed B on server (partial overlap)
  const serverRoster = new Map([[userA.user_id, userA]]);
  const { container, rosterInput, notice, writes } = await mountRosterContest({
    path: '/4',
    baseline: [userA, userB],
    directory,
    onListParticipants: () => Response.json({ code: 'OK', data: [...serverRoster.values()] }),
    onWrite: (method, pathname, body) => {
      if (pathname === '/api/admin/contests/4/participants' && method === 'POST') {
        for (const id of (body as { user_ids: number[] }).user_ids) {
          const u = directory.find((d) => d.user_id === id);
          if (u) serverRoster.set(id, u);
        }
      }
      if (pathname === '/api/admin/contests/4/participants/batch-remove' && method === 'POST') {
        for (const id of (body as { user_ids: number[] }).user_ids) serverRoster.delete(id);
      }
      return Response.json({ code: 'OK', data: null });
    },
  });

  // Replace [A, B] with [C]: server already dropped B, so only A is removed and C is added
  rosterInput.value = userC.username;
  rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('+新增 1'));

  notice.mockClear();
  const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '保存',
  )!;
  saveBtn.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({
        severity: 'success',
        summary: '已确认添加请求覆盖 1 人。已确认移除请求覆盖 1 人。',
      }),
    ),
  );
  expect(writes).toEqual([
    {
      method: 'POST',
      pathname: '/api/admin/contests/4/participants',
      body: { user_ids: [3] },
    },
    {
      method: 'POST',
      pathname: '/api/admin/contests/4/participants/batch-remove',
      body: { user_ids: [1] },
    },
  ]);
  expect([...serverRoster.keys()]).toEqual([3]);
});

async function pickFirstProblemInDialog(container: HTMLElement) {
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
}

function toggleAdvanced(container: HTMLElement) {
  const advBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find((b) =>
    b.textContent?.includes('高级设置'),
  );
  if (!advBtn) throw new Error('Missing advanced settings toggle button');
  advBtn.click();
  return advBtn;
}

it.each([false, true])(
  'defaults open_case_result to false on fresh create and preserves toggle across collapse (enable=%s)',
  async (enable) => {
    const creates: Array<Record<string, unknown>> = [];
    const { container, router } = await mountForm('/', [optimized]);
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/languages') return Response.json({ code: 'OK', data: [optimized] });
      if (pathname === '/api/tags') return Response.json({ code: 'OK', data: [] });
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
        creates.push((await request.json()) as Record<string, unknown>);
        return Response.json({ code: 'OK', data: { id: 88 } });
      }
      throw new Error(`Unexpected request: ${request.method} ${pathname}`);
    });

    const titleInput = await vi.waitFor(() => {
      const input = container.querySelector<HTMLInputElement>('#contest-title');
      if (!input) throw new Error('Missing contest title');
      return input;
    });
    titleInput.value = '新生热身赛';
    titleInput.dispatchEvent(new Event('input'));

    const advBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find((b) =>
      b.textContent?.includes('高级设置'),
    );
    expect(advBtn?.getAttribute('aria-expanded')).toBe('false');
    const toggle = container.querySelector<HTMLInputElement>('#contest-open-case-result');
    expect(toggle?.checked).toBe(false);

    if (enable) {
      toggleAdvanced(container);
      await vi.waitFor(() => expect(advBtn?.getAttribute('aria-expanded')).toBe('true'));
      toggle?.click();
      await vi.waitFor(() => expect(toggle?.checked).toBe(true));
      toggleAdvanced(container);
      await vi.waitFor(() => expect(advBtn?.getAttribute('aria-expanded')).toBe('false'));
      expect(toggle?.checked).toBe(true);
    }

    await pickFirstProblemInDialog(container);
    const submitBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    submitBtn.click();
    await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('AdminContests'));
    expect(creates).toHaveLength(1);
    expect(creates[0]?.open_case_result).toBe(enable);
    expect(creates[0]?.code_share).toBe(false);
  },
);

it.each([
  { loaded: true, latest: false },
  { loaded: false, latest: true },
])(
  'preserves concurrent server open_case_result flip ($loaded -> $latest) when editing only title while collapsed, syncs UI, and skips redundant second PUT',
  async ({ loaded, latest }) => {
    let getCount = 0;
    let currentTitle = '并发保护赛';
    const puts: Array<Record<string, unknown>> = [];
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/languages') return Response.json({ code: 'OK', data: [optimized] });
      if (pathname === '/api/admin/contests/4' && request.method === 'GET') {
        getCount += 1;
        return Response.json({
          code: 'OK',
          data: {
            id: 4,
            title: currentTitle,
            start_time: '2026-12-22T12:00:00Z',
            end_time: '2026-12-22T14:00:00Z',
            access_mode: 'public',
            has_password: false,
            is_visible: true,
            hide_admin_in_rank: true,
            open_case_result: getCount === 1 ? loaded : latest,
            code_share: getCount === 1 ? false : true,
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
        const body = (await request.json()) as Record<string, unknown>;
        puts.push(body);
        currentTitle = String(body.title);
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
    const notice = vi.spyOn(app.config.globalProperties.$toast, 'add');
    app.mount(container);

    const getTitleInput = () =>
      vi.waitFor(() => {
        const input = container.querySelector<HTMLInputElement>('#contest-title');
        if (!input) throw new Error('Contest not loaded');
        return input;
      });
    const getSaveBtn = () =>
      [...container.querySelectorAll<HTMLButtonElement>('button')].find(
        (btn) => btn.textContent?.trim() === '保存',
      )!;

    const titleInput = await getTitleInput();
    expect(titleInput.value).toBe('并发保护赛');
    expect(
      [...container.querySelectorAll<HTMLButtonElement>('button')]
        .find((b) => b.textContent?.includes('高级设置'))
        ?.getAttribute('aria-expanded'),
    ).toBe('false');

    // Edit ONLY title while advanced settings stays collapsed
    titleInput.value = '并发保护赛（改标题）';
    titleInput.dispatchEvent(new Event('input'));
    getSaveBtn().click();
    await vi.waitFor(() =>
      expect(notice).toHaveBeenCalledWith(
        expect.objectContaining({ severity: 'success', summary: '比赛设置已保存。' }),
      ),
    );
    await vi.waitFor(() => expect(getCount).toBe(3));
    expect(puts).toHaveLength(1);
    expect(puts[0]?.open_case_result).toBe(latest);
    expect(puts[0]?.code_share).toBe(true);

    // Expanding advanced settings displays the server-confirmed latest value
    await getTitleInput();
    const advBtn = toggleAdvanced(container);
    await vi.waitFor(() => expect(advBtn.getAttribute('aria-expanded')).toBe('true'));
    const toggle = container.querySelector<HTMLInputElement>('#contest-open-case-result');
    expect(toggle?.checked).toBe(latest);

    // Saving a second time without new edits sends NO redundant PUT
    getSaveBtn().click();
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(puts).toHaveLength(1);
  },
);

it('submits explicit open_case_result toggle, syncs in-place without reload on partial failure, treats toggle-then-revert as unchanged, retains draft on failure, and skips PUT on untouched roster-only save', async () => {
  let getCount = 0;
  let serverOpenCase = false;
  let serverCodeShare = true;
  let serverTitle = '开关行为赛';
  let failNextPut = false;
  let failNextParticipants = false;
  const puts: Array<Record<string, unknown>> = [];
  const participantAdds: unknown[] = [];
  const userA = makeUsers(1, 1, 'alice')[0]!;
  const userB = makeUsers(2, 1, 'bobby')[0]!;
  const serverParticipants: RosterUserFixture[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/languages') return Response.json({ code: 'OK', data: [optimized] });
    if (pathname === '/api/admin/contests/4' && request.method === 'GET') {
      getCount += 1;
      return Response.json({
        code: 'OK',
        data: {
          id: 4,
          title: serverTitle,
          start_time: '2026-12-22T12:00:00Z',
          end_time: '2026-12-22T14:00:00Z',
          access_mode: 'private',
          has_password: false,
          is_visible: true,
          hide_admin_in_rank: true,
          open_case_result: serverOpenCase,
          code_share: serverCodeShare,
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
      return Response.json({ code: 'OK', data: [...serverParticipants] });
    }
    if (pathname === '/api/admin/contests/users/resolve' && request.method === 'POST') {
      const body = (await request.json()) as { usernames?: string[]; student_nos?: string[] };
      return Response.json({
        code: 'OK',
        data: buildBackendResolveResponse(body, [userA, userB]),
      });
    }
    if (pathname === '/api/admin/contests/4/participants' && request.method === 'POST') {
      const body = (await request.json()) as { user_ids: number[] };
      participantAdds.push(body);
      if (failNextParticipants) {
        failNextParticipants = false;
        return Response.json(
          { code: 'BAD_REQUEST', message: '名单写入失败', trace_id: 'err-p' },
          { status: 400 },
        );
      }
      for (const id of body.user_ids) {
        const found = [userA, userB].find((u) => u.user_id === id);
        if (found && !serverParticipants.some((u) => u.user_id === id)) {
          serverParticipants.push(found);
        }
      }
      return Response.json({ code: 'OK', data: null });
    }
    if (pathname === '/api/admin/contests/4' && request.method === 'PUT') {
      const body = (await request.json()) as Record<string, unknown>;
      puts.push(body);
      if (failNextPut) {
        failNextPut = false;
        return Response.json(
          { code: 'INTERNAL_ERROR', message: '保存失败', trace_id: 'err' },
          { status: 500 },
        );
      }
      serverOpenCase = Boolean(body.open_case_result);
      serverTitle = String(body.title);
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
  const notice = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(container);

  const waitFormReady = () =>
    vi.waitFor(() => {
      const input = container.querySelector<HTMLInputElement>('#contest-title');
      if (!input) throw new Error('Contest form not ready');
      return {
        titleInput: input,
        rosterInput: container.querySelector<HTMLTextAreaElement>('#contest-roster')!,
        saveBtn: [...container.querySelectorAll<HTMLButtonElement>('button')].find(
          (btn) => btn.textContent?.trim() === '保存',
        )!,
      };
    });

  // 1) Roster-only save with untouched core fields sends NO core PUT
  let ui = await waitFormReady();
  expect(ui.titleInput.value).toBe('开关行为赛');
  ui.rosterInput.value = userA.username;
  ui.rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('+新增 1'));
  notice.mockClear();
  const getsBeforeStep1 = getCount;
  ui.saveBtn.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success' })),
  );
  await vi.waitFor(() => expect(getCount).toBe(getsBeforeStep1 + 1));
  expect(participantAdds).toHaveLength(1);
  expect(puts).toHaveLength(0);

  // 2) Explicitly toggle open_case_result alone -> failure retains draft -> retry succeeds & preserves latest.code_share
  ui = await waitFormReady();
  toggleAdvanced(container);
  let toggle = container.querySelector<HTMLInputElement>('#contest-open-case-result')!;
  expect(toggle.checked).toBe(false);
  failNextPut = true;
  toggle.click();
  await vi.waitFor(() => expect(toggle.checked).toBe(true));
  notice.mockClear();
  ui.saveBtn.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error' })),
  );
  await vi.waitFor(() => expect(ui.saveBtn.disabled).toBe(false));
  expect(puts).toHaveLength(1);
  expect(puts[0]?.open_case_result).toBe(true);
  expect(puts[0]?.code_share).toBe(true);
  // Draft stays true after failure and retry submits PUT again
  expect(toggle.checked).toBe(true);
  notice.mockClear();
  const getsBeforeStep2Retry = getCount;
  ui.saveBtn.click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(
      expect.objectContaining({ severity: 'success', summary: '比赛设置已保存。' }),
    ),
  );
  // 1 pre-update GET + 1 post-save load() GET
  await vi.waitFor(() => expect(getCount).toBe(getsBeforeStep2Retry + 2));
  expect(puts).toHaveLength(2);
  expect(puts[1]?.open_case_result).toBe(true);
  expect(puts[1]?.code_share).toBe(true);

  // 3) Toggle true -> false -> true (net unchanged) + title edit + failing roster write (no reload!)
  // while server concurrently flipped open_case_result to false:
  // core PUT preserves latest false, in-place sync updates toggle to false, and retry skips redundant core PUT.
  ui = await waitFormReady();
  toggle = container.querySelector<HTMLInputElement>('#contest-open-case-result')!;
  expect(toggle.checked).toBe(true);
  serverOpenCase = false;
  failNextParticipants = true;
  toggle.click();
  await vi.waitFor(() => expect(toggle.checked).toBe(false));
  toggle.click();
  await vi.waitFor(() => expect(toggle.checked).toBe(true));
  ui.titleInput.value = '开关行为赛 v2';
  ui.titleInput.dispatchEvent(new Event('input'));
  ui.rosterInput.value = `${userA.username}\n${userB.username}`;
  ui.rosterInput.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="解析名单"]')?.click();
  await vi.waitFor(() => expect(container.textContent).toContain('+新增 1'));
  notice.mockClear();
  ui.saveBtn.click();
  await vi.waitFor(() => expect(puts).toHaveLength(3));
  await vi.waitFor(() => expect(container.textContent).toContain('名单写入失败'));
  await vi.waitFor(() =>
    expect(notice).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error' })),
  );
  await vi.waitFor(() => expect(ui.saveBtn.getAttribute('data-p-loading')).not.toBe('true'));
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(puts[2]?.open_case_result).toBe(false);
  // In-place sync without load(): toggle reflects confirmed server false immediately
  expect(toggle.checked).toBe(false);
  // Retry Save: core PUT is NOT resent (remains 3), only pending roster add is retried and succeeds
  const getsBeforeRetry = getCount;
  ui.saveBtn.click();
  await vi.waitFor(() => expect(participantAdds).toHaveLength(3));
  await vi.waitFor(() => expect(getCount).toBe(getsBeforeRetry + 1));
  expect(puts).toHaveLength(3);
  expect(serverParticipants.map((u) => u.user_id)).toEqual([userA.user_id, userB.user_id]);
});

it.each([
  { overrideToFalse: false, expected: true },
  { overrideToFalse: true, expected: false },
])(
  'hydrates source open_case_result on copy and submits hydrated or overridden value (override=%s)',
  async ({ overrideToFalse, expected }) => {
    const creates: Array<Record<string, unknown>> = [];
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/languages') return Response.json({ code: 'OK', data: [optimized] });
      if (pathname === '/api/admin/contests/4' && request.method === 'GET') {
        return Response.json({
          code: 'OK',
          data: {
            id: 4,
            title: '模板赛',
            start_time: '2026-12-22T12:00:00Z',
            end_time: '2026-12-22T14:00:00Z',
            access_mode: 'public',
            has_password: false,
            is_visible: true,
            hide_admin_in_rank: true,
            open_case_result: true,
            code_share: true,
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
      if (pathname === '/api/admin/contests' && request.method === 'POST') {
        creates.push((await request.json()) as Record<string, unknown>);
        return Response.json({ code: 'OK', data: { id: 91 } });
      }
      throw new Error(`Unexpected request: ${request.method} ${pathname}`);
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
    await router.push('/?copy=4');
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

    await vi.waitFor(() => {
      const input = container.querySelector<HTMLInputElement>('#contest-title');
      if (!input || input.value !== '模板赛') throw new Error('Copy source not loaded');
    });
    const advBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find((b) =>
      b.textContent?.includes('高级设置'),
    );
    expect(advBtn?.getAttribute('aria-expanded')).toBe('false');
    const toggle = container.querySelector<HTMLInputElement>('#contest-open-case-result')!;
    expect(toggle.checked).toBe(true);

    if (overrideToFalse) {
      toggleAdvanced(container);
      toggle.click();
      await vi.waitFor(() => expect(toggle.checked).toBe(false));
    }

    const saveBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '保存',
    )!;
    saveBtn.click();
    await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('AdminContests'));
    expect(creates).toHaveLength(1);
    expect(creates[0]?.open_case_result).toBe(expected);
    expect(creates[0]?.code_share).toBe(true);
  },
);

it('hides advanced settings and open_case_result from roster-only collaborators', async () => {
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/languages') return Response.json({ code: 'OK', data: [optimized] });
    if (pathname === '/api/admin/contests/4' && request.method === 'GET') {
      return Response.json({
        code: 'OK',
        data: {
          id: 4,
          title: '协作者只读核心赛',
          start_time: '2026-12-22T12:00:00Z',
          end_time: '2026-12-22T14:00:00Z',
          access_mode: 'private',
          has_password: false,
          is_visible: true,
          hide_admin_in_rank: true,
          open_case_result: true,
          code_share: false,
          language_ids: [17],
          problems: [{ problem_id: 101, display_seq: 0 }],
          collaborators: [],
          can_edit_core: false,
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
      return Response.json({ code: 'OK', data: [] });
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
    id: 9,
    username: 'helper',
    nickname: 'Helper',
    password_initialized: true,
    roles: [],
    perms: ['contest:update'],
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

  await vi.waitFor(() =>
    expect(container.textContent).toContain('当前账号可管理参赛名单，但没有修改比赛设置的权限。'),
  );
  expect(container.querySelector('#contest-open-case-result')).toBeNull();
  expect(container.textContent).not.toContain('高级设置');
  expect(container.textContent).not.toContain('是否开放测试点判题详情');
});
