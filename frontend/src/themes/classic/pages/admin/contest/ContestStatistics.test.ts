import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession, type AuthUser } from '@/features/auth/session';
import ContestStatistics from './ContestStatistics.vue';

vi.mock('primevue/chart', () => ({
  default: {
    props: ['type', 'data', 'options'],
    template: '<div data-testid="chart-mock" :data-chart-type="type" />',
  },
}));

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
  vi.restoreAllMocks();
});

afterAll(() => vi.unstubAllGlobals());

it('renders modernized KPI cards, charts, expandable problem verdict columns, and student stats', async () => {
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/contests/12') {
      return Response.json({
        code: 'OK',
        data: {
          id: 12,
          title: '2026 春季程序设计赛',
          phase: 'running',
          start_time: '2026-12-26T00:00:00Z',
          end_time: '2026-12-26T05:00:00Z',
          can_edit_core: true,
          can_manage: true,
        },
      });
    }
    if (pathname === '/api/admin/contests/12/statistics') {
      return Response.json({
        code: 'OK',
        data: {
          registered_count: 80,
          active_submitter_count: 60,
          total_submissions: 200,
          total_ac: 90,
          can_view_student_statistics: true,
          problems: [
            {
              problem_id: 1001,
              display_seq: 0,
              title: 'A+B Problem',
              submission_count: 100,
              ac_count: 60,
              wa_count: 25,
              tle_count: 5,
              mle_count: 2,
              re_count: 3,
              ce_count: 4,
              other_count: 1,
              distinct_submitters: 55,
            },
          ],
          trend: [
            {
              start_at: '2026-12-26T00:00:00Z',
              end_at: '2026-12-26T01:00:00Z',
              submission_count: 45,
            },
          ],
        },
      });
    }
    if (pathname === '/api/admin/contests/12/statistics/students') {
      return Response.json({
        code: 'OK',
        data: {
          total: 1,
          page: 1,
          page_size: 20,
          problem_count: 1,
          items: [
            {
              user_id: 7,
              username: 'alice',
              nickname: '爱丽丝',
              solved_count: 1,
              submission_count: 3,
            },
          ],
        },
      });
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });

  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/admin/contests', name: 'AdminContests', component: placeholder },
      { path: '/contests/:contestId', name: 'Contest', component: placeholder },
      { path: '/admin/contests/:contestId/edit', name: 'EditContest', component: placeholder },
      {
        path: '/contests/:contestId/problems/:seq',
        name: 'ContestProblem',
        component: placeholder,
      },
      {
        path: '/admin/contests/:contestId/statistics',
        name: 'ContestStats',
        component: ContestStatistics,
      },
    ],
  });
  await router.push('/admin/contests/12/statistics');

  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 1,
    username: 'admin',
    nickname: 'Admin',
    password_initialized: true,
    roles: ['admin'],
    perms: ['contest:view:all', 'contest:update:all'],
  };

  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(ContestStatistics)
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  app.mount(container);

  await vi.waitFor(() => expect(container.textContent).toContain('2026 春季程序设计赛'));
  expect(container.firstElementChild?.classList.contains('max-w-7xl')).toBe(false);
  expect(container.firstElementChild?.classList.contains('w-full')).toBe(true);
  await vi.waitFor(() => expect(container.textContent).toContain('A+B Problem'));
  expect(container.textContent).toContain('整体通过率 45.0%');
  expect(container.textContent).toContain('参赛提交率 75.0%');
  expect(container.querySelectorAll('[data-testid="chart-mock"]')).toHaveLength(2);
  await vi.waitFor(() => expect(container.textContent).toContain('爱丽丝'));

  // Toggle verdict breakdown columns
  const expandBtn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.includes('展开判决明细'),
  );
  if (!expandBtn) throw new Error('Missing expand verdict button');
  expandBtn.click();
  await vi.waitFor(() => expect(container.textContent).toContain('WA'));
  expect(container.textContent).toContain('TLE');
  // Without submission:view:all, export buttons remain hidden
  expect(container.textContent).not.toContain('导出所有 AC 提交');
  expect(container.textContent).not.toContain('导出全部提交');
});

async function mountStatisticsPage(
  user: AuthUser,
  canViewStudentStatistics: boolean,
  onExport?: (request: Request) => Promise<Response>,
) {
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname.endsWith('/submissions/export') && onExport) {
      return onExport(request);
    }
    if (pathname.startsWith('/api/contests/')) {
      const id = Number(pathname.split('/').at(-1));
      return Response.json({
        code: 'OK',
        data: {
          id,
          title: `比赛 ${id}`,
          phase: 'running',
          start_time: '2026-12-26T00:00:00Z',
          end_time: '2026-12-26T05:00:00Z',
          can_edit_core: true,
          can_manage: canViewStudentStatistics,
        },
      });
    }
    if (pathname.endsWith('/statistics')) {
      return Response.json({
        code: 'OK',
        data: {
          registered_count: 10,
          active_submitter_count: 8,
          total_submissions: 20,
          total_ac: 10,
          can_view_student_statistics: canViewStudentStatistics,
          problems: [],
          trend: [],
        },
      });
    }
    if (pathname.endsWith('/statistics/students')) {
      return Response.json({
        code: 'OK',
        data: { total: 0, page: 1, page_size: 20, problem_count: 0, items: [] },
      });
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });

  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/admin/contests', name: 'AdminContests', component: placeholder },
      { path: '/contests/:contestId', name: 'Contest', component: placeholder },
      { path: '/admin/contests/:contestId/edit', name: 'EditContest', component: placeholder },
      {
        path: '/contests/:contestId/problems/:seq',
        name: 'ContestProblem',
        component: placeholder,
      },
      {
        path: '/admin/contests/:contestId/statistics',
        name: 'ContestStats',
        component: ContestStatistics,
      },
    ],
  });
  await router.push('/admin/contests/12/statistics');

  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = user;

  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    render: () => [h(Toast, { position: 'top-center' }), h(ContestStatistics)],
  })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  app.mount(container);

  await vi.waitFor(() => expect(container.textContent).toContain('比赛 12'));
  return { container, router };
}

it.each([
  {
    label: 'collaborator with ContestAdminRead + submission:view:all',
    user: {
      id: 2,
      username: 'collab',
      nickname: 'Collab',
      password_initialized: true,
      roles: ['teacher'],
      perms: ['contest:update', 'submission:view:all'],
    },
    canViewStudents: true,
    visible: true,
  },
  {
    label: 'sysadmin with canViewStudents',
    user: {
      id: 1,
      username: 'root',
      nickname: 'Root',
      password_initialized: true,
      roles: ['sysadmin'],
      perms: [],
    },
    canViewStudents: true,
    visible: true,
  },
  {
    label: 'read-only viewer with contest:view:all + submission:view:all',
    user: {
      id: 3,
      username: 'viewer',
      nickname: 'Viewer',
      password_initialized: true,
      roles: ['teacher'],
      perms: ['contest:view:all', 'submission:view:all'],
    },
    canViewStudents: false,
    visible: false,
  },
  {
    label: 'collaborator with submission:view:all only (no ContestAdminRead)',
    user: {
      id: 4,
      username: 'subonly',
      nickname: 'SubOnly',
      password_initialized: true,
      roles: ['user'],
      perms: ['submission:view:all'],
    },
    canViewStudents: true,
    visible: false,
  },
])(
  'enforces statistics export button visibility for $label',
  async ({ user, canViewStudents, visible }) => {
    const { container } = await mountStatisticsPage(user, canViewStudents);
    expect(container.textContent?.includes('导出所有 AC 提交')).toBe(visible);
    expect(container.textContent?.includes('导出全部提交')).toBe(visible);
  },
);

it('exports from statistics page with locking, 429/5xx handling, and abort on contest switch', async () => {
  const calls: { path: string; scope: string | null; cache: RequestCache; signal: AbortSignal }[] =
    [];
  let resolvePending!: (response: Response) => void;
  let mode: 'ok' | '429' | '503' | 'pending' = 'ok';
  const createObjectURL = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:stats-zip');
  const revokeObjectURL = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
  const downloads: string[] = [];
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    downloads.push(this.download);
  });

  const { container, router } = await mountStatisticsPage(
    {
      id: 2,
      username: 'manager',
      nickname: 'Manager',
      password_initialized: true,
      roles: ['admin'],
      perms: ['contest:update:all', 'submission:view:all'],
    },
    true,
    (request) => {
      const url = new URL(request.url, 'http://localhost');
      calls.push({
        path: url.pathname,
        scope: url.searchParams.get('scope'),
        cache: request.cache,
        signal: request.signal,
      });
      if (mode === '429') {
        return Promise.resolve(
          Response.json(
            {
              code: 'RATE_LIMIT_EXCEEDED',
              message: '当前导出任务较多，请稍后重试',
              trace_id: 'r1',
            },
            { status: 429 },
          ),
        );
      }
      if (mode === '503') {
        return Promise.resolve(
          Response.json(
            { code: 'INTERNAL_ERROR', message: 'panic stack detail', trace_id: 'r2' },
            { status: 503 },
          ),
        );
      }
      if (mode === 'pending') {
        return new Promise<Response>((resolve) => {
          resolvePending = resolve;
        });
      }
      return Promise.resolve(
        new Response(new Blob(['zip'], { type: 'application/zip' }), {
          status: 200,
          headers: { 'Content-Type': 'application/zip' },
        }),
      );
    },
  );

  const allBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '导出全部提交',
  );
  const acBtn = [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '导出所有 AC 提交',
  );
  if (!allBtn || !acBtn) throw new Error('Missing statistics export buttons');

  // Successful export
  allBtn.click();
  await vi.waitFor(() => expect(downloads).toEqual(['比赛提交_比赛_12_全部.zip']));
  expect(calls[0]).toMatchObject({
    path: '/api/admin/contests/12/submissions/export',
    scope: 'all',
    cache: 'no-store',
  });
  expect(createObjectURL).toHaveBeenCalledTimes(1);
  await vi.waitFor(() => expect(revokeObjectURL).toHaveBeenCalledWith('blob:stats-zip'));

  // 429 serverMessage
  mode = '429';
  acBtn.click();
  await vi.waitFor(() => {
    expect(document.body.textContent).toContain('当前导出任务较多，请稍后重试');
  });

  // 503 sanitized
  mode = '503';
  acBtn.click();
  await vi.waitFor(() => {
    expect(document.body.textContent).toContain('请求失败，请稍后重试');
  });
  expect(document.body.textContent).not.toContain('panic stack detail');

  // Abort on contest switch without stray download
  mode = 'pending';
  acBtn.click();
  await vi.waitFor(() => expect(acBtn.disabled).toBe(true));
  const pendingSignal = calls.at(-1)?.signal;
  expect(pendingSignal?.aborted).toBe(false);
  await router.push('/admin/contests/13/statistics');
  expect(pendingSignal?.aborted).toBe(true);
  resolvePending(new Response(new Blob(['late']), { status: 200 }));
  await vi.waitFor(() => expect(container.textContent).toContain('比赛 13'));
  expect(downloads).toEqual(['比赛提交_比赛_12_全部.zip']);
});
