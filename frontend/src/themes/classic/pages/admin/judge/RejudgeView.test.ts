import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import ConfirmationService from 'primevue/confirmationservice';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import RejudgeView from './RejudgeView.vue';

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

async function mountRejudge(perms: string[]) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: RejudgeView }],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 1,
    username: 'admin',
    nickname: 'Admin',
    password_initialized: true,
    roles: ['admin'],
    perms,
  };
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(RejudgeView)
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .use(ConfirmationService)
    .provide(authSessionKey, auth);
  app.mount(container);
  return container;
}

it('displays stuck submission preview and submits stuck rejudge scope after confirmation', async () => {
  const rejudgeBodies: unknown[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/admin/contests') {
      return Response.json({ code: 'OK', data: { items: [], total: 0 } });
    }
    if (pathname === '/api/admin/problems' || pathname === '/api/problems') {
      return Response.json({ code: 'OK', data: { items: [], total: 0 } });
    }
    if (pathname === '/api/admin/monitor/stuck-submissions') {
      return Response.json({
        code: 'OK',
        data: [
          {
            id: 501,
            problem_id: 10,
            user_id: 2,
            status: 5,
            judge_version: 1,
            created_at: '2026-12-26T00:00:00Z',
            updated_at: '2026-12-26T00:00:00Z',
            stuck_secs: 600,
          },
        ],
      });
    }
    if (pathname === '/api/admin/rejudge' && request.method === 'POST') {
      rejudgeBodies.push(await request.json());
      return Response.json({ code: 'OK', data: { total_count: 1, failed_count: 0 } });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  const container = await mountRejudge([
    'judge:rejudge',
    'problem:view:all',
    'problem:update:all',
    'contest:update:all',
    'monitor:view',
  ]);

  await vi.waitFor(() => expect(container.textContent).toContain('当前 1 条卡住'));
  const trigger = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '重判所有卡住提交',
  );
  if (!trigger) throw new Error('Missing stuck rejudge button');
  trigger.click();

  const confirmBtn = await vi.waitFor(() => {
    const btn = Array.from(document.querySelectorAll<HTMLButtonElement>('button')).find(
      (el) => el.textContent?.trim() === '确认重判',
    );
    if (!btn) throw new Error('Missing confirm rejudge button');
    return btn;
  });
  confirmBtn.click();

  await vi.waitFor(() => expect(rejudgeBodies).toHaveLength(1));
  expect(rejudgeBodies[0]).toEqual({ scope: 'stuck', threshold_secs: 300 });
});

it('resolves display_id to internal problem_id via searchable problem selector before submitting rejudge', async () => {
  const rejudgeBodies: unknown[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/admin/contests') {
      return Response.json({ code: 'OK', data: { items: [], total: 0 } });
    }
    if (pathname === '/api/admin/problems') {
      return Response.json({
        code: 'OK',
        data: {
          items: [
            {
              id: 88,
              display_id: '2522',
              title: '经典区间求和',
              difficulty: 1,
              visibility: 1,
              time_limit: 1000,
              memory_limit: 262144,
              created_at: '2026-12-26T00:00:00Z',
              updated_at: '2026-12-26T00:00:00Z',
            },
          ],
          total: 1,
        },
      });
    }
    if (pathname === '/api/admin/rejudge' && request.method === 'POST') {
      rejudgeBodies.push(await request.json());
      return Response.json({ code: 'OK', data: { total_count: 5, failed_count: 0 } });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  const container = await mountRejudge(['judge:rejudge', 'problem:view:all', 'problem:update:all']);

  const problemCombobox = await vi.waitFor(() => {
    const el = container.querySelector<HTMLElement>('[role="combobox"][aria-label="选择题目"]');
    const wrapper = el?.closest('.p-select');
    if (!el || !wrapper || wrapper.querySelector('.p-select-loading-icon')) {
      throw new Error('Problem combobox not ready');
    }
    return el;
  });
  problemCombobox.click();

  const option = await vi.waitFor(() => {
    const el = Array.from(document.querySelectorAll<HTMLElement>('[role="option"]')).find((item) =>
      item.textContent?.includes('展示 2522'),
    );
    if (!el) throw new Error('Missing display_id 2522 option');
    return el;
  });
  option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
  option.click();

  const startBtn = await vi.waitFor(() => {
    const btn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
      (el) => el.textContent?.trim() === '开始题目重判',
    );
    if (!btn || btn.disabled) throw new Error('Problem rejudge button still disabled');
    return btn;
  });
  startBtn.click();

  const confirmBtn = await vi.waitFor(() => {
    const btn = Array.from(document.querySelectorAll<HTMLButtonElement>('button')).find(
      (el) => el.textContent?.trim() === '确认重判',
    );
    if (!btn) throw new Error('Missing confirm rejudge button');
    return btn;
  });
  confirmBtn.click();

  await vi.waitFor(() => expect(rejudgeBodies).toHaveLength(1));
  expect(rejudgeBodies[0]).toEqual({ scope: 'problem', problem_id: 88, include_contest: false });
});

it.each([
  {
    label: 'global manager with contest:update:all',
    perms: ['judge:rejudge', 'problem:view:all', 'problem:update:all', 'contest:update:all'],
    expected: '该题目暂无练习提交可重判；如需重判竞赛提交，请勾选「包括竞赛提交」。',
  },
  {
    label: 'teacher without contest:update:all',
    perms: ['judge:rejudge', 'problem:view:all', 'problem:update'],
    expected:
      '该题目暂无练习提交可重判；如需重判竞赛提交，请联系具备全局竞赛管理权限的管理员处理。',
  },
])(
  'shows permission-appropriate hint when problem rejudge matches zero submissions ($label)',
  async ({ perms, expected }) => {
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/admin/contests') {
        return Response.json({ code: 'OK', data: { items: [], total: 0 } });
      }
      if (pathname === '/api/admin/problems') {
        return Response.json({
          code: 'OK',
          data: {
            items: [
              {
                id: 2624,
                display_id: '2624',
                title: '竞赛专属题',
                difficulty: 2,
                visibility: 2,
                time_limit: 1000,
                memory_limit: 262144,
                created_at: '2026-12-26T00:00:00Z',
                updated_at: '2026-12-26T00:00:00Z',
              },
            ],
            total: 1,
          },
        });
      }
      if (pathname === '/api/admin/rejudge' && request.method === 'POST') {
        return Response.json({ code: 'OK', data: { total_count: 0, failed_count: 0 } });
      }
      throw new Error(`Unexpected request: ${request.method} ${pathname}`);
    });

    const container = await mountRejudge(perms);
    const toastAdd = vi.spyOn(app!.config.globalProperties.$toast, 'add');

    const problemCombobox = await vi.waitFor(() => {
      const el = container.querySelector<HTMLElement>('[role="combobox"][aria-label="选择题目"]');
      const wrapper = el?.closest('.p-select');
      if (!el || !wrapper || wrapper.querySelector('.p-select-loading-icon')) {
        throw new Error('Problem combobox not ready');
      }
      return el;
    });
    problemCombobox.click();

    const option = await vi.waitFor(() => {
      const el = Array.from(document.querySelectorAll<HTMLElement>('[role="option"]')).find(
        (item) => item.textContent?.includes('竞赛专属题'),
      );
      if (!el) throw new Error('Missing problem option');
      return el;
    });
    option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    option.click();

    const startBtn = await vi.waitFor(() => {
      const btn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
        (el) => el.textContent?.trim() === '开始题目重判',
      );
      if (!btn || btn.disabled) throw new Error('Start button still disabled');
      return btn;
    });
    startBtn.click();

    const confirmBtn = await vi.waitFor(() => {
      const btn = Array.from(document.querySelectorAll<HTMLButtonElement>('button')).find(
        (el) => el.textContent?.trim() === '确认重判',
      );
      if (!btn) throw new Error('Missing confirm rejudge button');
      return btn;
    });
    confirmBtn.click();

    await vi.waitFor(() =>
      expect(toastAdd).toHaveBeenCalledWith(
        expect.objectContaining({
          severity: 'info',
          summary: expected,
        }),
      ),
    );
  },
);
