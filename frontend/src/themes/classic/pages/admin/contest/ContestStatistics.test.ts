import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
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
});
