import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import { acceptanceRate } from '@/features/admin/monitorPresentation';
import type { ErrorSummary, OperationLog } from '@/features/admin/monitorApi';
import DashboardView from './DashboardView.vue';

const { api, contestApi, init, dispose } = vi.hoisted(() => {
  const disposeChart = vi.fn();
  return {
    api: {
      getMonitorOverview: vi.fn(),
      getSystemHealth: vi.fn(),
      getMonitorError: vi.fn(),
      listMonitorErrors: vi.fn(),
      listOperationLogs: vi.fn(),
      listStuckSubmissions: vi.fn(),
      resolveMonitorError: vi.fn(),
    },
    contestApi: {
      getContest: vi.fn(),
    },
    init: vi.fn(() => ({ setOption: vi.fn(), dispose: disposeChart, resize: vi.fn() })),
    dispose: disposeChart,
  };
});

vi.mock('@/features/admin/monitorApi', () => api);
vi.mock('@/features/contests/api', () => contestApi);
vi.mock('echarts/core', () => ({ use: vi.fn(), init }));
vi.mock('echarts/charts', () => ({ LineChart: {}, BarChart: {} }));
vi.mock('echarts/components', () => ({ GridComponent: {}, TooltipComponent: {} }));
vi.mock('echarts/renderers', () => ({ CanvasRenderer: {} }));

const createdAt = '2026-12-24T00:00:00Z';
const healthy = { postgres: { healthy: true }, judgers: [] };
const overview = {
  summary: { today_submissions: 0, today_accepted: 0, total_users: 54, total_judgers: 0 },
  active_contests: [],
  today_languages: [],
  hourly_trend: [{ hour_start: createdAt, submissions: 1, accepted: 0, system_errors: 1 }],
};
let app: ReturnType<typeof createApp> | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  vi.clearAllMocks();
  for (const mock of Object.values(api)) mock.mockReset();
  contestApi.getContest.mockReset();
});

async function mountDashboard(size = 0, perms: string[] = ['monitor:view']) {
  const errors: ErrorSummary[] = Array.from({ length: size }, (_, index) => ({
    id: 100 + index,
    message: `错误摘要 ${index + 1}`,
    level: 'ERROR',
    service: 'api',
    is_resolved: false,
    created_at: createdAt,
  }));
  const operations: OperationLog[] = Array.from({ length: size }, (_, index) => ({
    id: 1000 + index,
    summary: `维护操作 ${index + 1}`,
    op_type: 'notice.create',
    target_type: index === 0 ? 'problem' : index === 1 ? 'testcase' : null,
    target_id: index === 0 ? 1001 : index === 1 ? 12 : null,
    target_label: index === 0 ? '题目 #1001 A+B Problem' : null,
    user_id: 7 + index,
    username: index === 0 ? 'alice_u' : index === 1 ? 'bob_u' : null,
    nickname: index === 0 ? '爱丽丝' : index === 1 ? '   ' : null,
    is_success: true,
    created_at: createdAt,
  }));
  api.getMonitorOverview.mockResolvedValue(overview);
  api.listMonitorErrors.mockResolvedValue({ items: errors, has_more: false });
  api.listOperationLogs.mockResolvedValue({ items: operations, has_more: false });
  api.getMonitorError.mockImplementation(async (id: number) => ({
    ...errors.find((item) => item.id === id),
    detail: `详细信息 ${id}`,
  }));
  api.resolveMonitorError.mockImplementation(async (id: number, isResolved: boolean) => ({
    id,
    is_resolved: isResolved,
  }));

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: DashboardView },
      {
        path: '/contests/:contestId/clarifications',
        name: 'Clarifications',
        component: { render: () => null },
      },
    ],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 7,
    username: 'operator',
    nickname: '值班员',
    roles: [],
    password_initialized: true,
    perms: [...perms],
  };
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp(DashboardView)
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  app.mount(page);
  return { page, auth, errors, operations };
}

function control(label: string, container: ParentNode) {
  const button = container.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
  if (!button) throw new Error(`Missing button ${label}`);
  return button;
}

it('offers a resource retry on initial failure without creating stale status', async () => {
  api.getSystemHealth.mockRejectedValueOnce(new Error('offline')).mockResolvedValue(healthy);
  const { page } = await mountDashboard();
  const retry = await vi.waitFor(() => control('重试系统健康', page));
  expect(page.textContent).not.toContain('数据已陈旧');
  expect(page.textContent).not.toContain('上次收到');
  retry.click();
  await vi.waitFor(() => expect(page.textContent).toContain('PostgreSQL'));
  expect(page.querySelector('[aria-label="重试系统健康"]')).toBeNull();
  expect(api.getSystemHealth).toHaveBeenCalledTimes(2);
  expect(api.getMonitorOverview).toHaveBeenCalledTimes(1);
});

it('keeps prior data, shows stale and retry together, and retries only the failed resource', async () => {
  api.getSystemHealth.mockResolvedValue(healthy);
  const { page } = await mountDashboard();
  await vi.waitFor(() => expect(page.textContent).toContain('PostgreSQL'));
  api.getSystemHealth.mockRejectedValueOnce(new Error('offline'));
  control('刷新仪表盘', page).click();
  const retry = await vi.waitFor(() => control('重试系统健康', page));
  expect(page.textContent).toContain('PostgreSQL');
  expect(page.textContent).toContain('数据已陈旧');
  expect(page.textContent).not.toContain('上次收到');
  expect(page.textContent).not.toContain('本地日');
  const overviewCalls = api.getMonitorOverview.mock.calls.length;
  const errorCalls = api.listMonitorErrors.mock.calls.length;
  const operationCalls = api.listOperationLogs.mock.calls.length;
  retry.click();
  await vi.waitFor(() => expect(page.querySelector('[aria-label="重试系统健康"]')).toBeNull());
  expect(page.textContent).not.toContain('数据已陈旧');
  expect(api.getSystemHealth).toHaveBeenCalledTimes(3);
  expect(api.getMonitorOverview).toHaveBeenCalledTimes(overviewCalls);
  expect(api.listMonitorErrors).toHaveBeenCalledTimes(errorCalls);
  expect(api.listOperationLogs).toHaveBeenCalledTimes(operationCalls);
});

it.each([55, 3])('renders exactly the first 50 entries or all %i shorter entries', async (size) => {
  api.getSystemHealth.mockResolvedValue(healthy);
  const { page, errors, operations } = await mountDashboard(size);
  const errorIds = () =>
    Array.from(page.querySelectorAll('[data-error-id]'), (row) =>
      Number(row.getAttribute('data-error-id')),
    );
  const operationIds = () =>
    Array.from(page.querySelectorAll('[data-operation-id]'), (row) =>
      Number(row.getAttribute('data-operation-id')),
    );
  await vi.waitFor(() => {
    expect(errorIds()).toEqual(errors.slice(0, 50).map(({ id }) => id));
    expect(operationIds()).toEqual(operations.slice(0, 50).map(({ id }) => id));
  });
  expect(new Set(errorIds()).size).toBe(Math.min(50, size));
  expect(new Set(operationIds()).size).toBe(Math.min(50, size));
  const lastId = 100 + Math.min(50, size) - 1;
  control(`查看错误 ${lastId}`, page).click();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain(`详细信息 ${lastId}`),
  );
  expect(api.getMonitorError.mock.calls[0]?.[0]).toBe(lastId);
});

it('clears protected metrics and diagnostics and disposes charts on permission loss', async () => {
  api.getSystemHealth.mockResolvedValue(healthy);
  const { page, auth } = await mountDashboard(3);
  await vi.waitFor(() => expect(init).toHaveBeenCalledOnce());
  expect(page.textContent).toContain('错误摘要 1');
  expect(page.textContent).toContain('0.0%');
  control('查看错误 100', page).click();
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeTruthy());
  if (!auth.state.user) throw new Error('Missing signed-in actor');
  auth.state.user.perms = [];
  await vi.waitFor(() => {
    expect(dispose).toHaveBeenCalledOnce();
    expect(page.textContent).not.toContain('错误摘要 1');
    expect(page.textContent).not.toContain('0.0%');
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});

it('formats a measured AC ratio and preserves missing measurements', () => {
  expect(acceptanceRate(0, 0)).toBe('0.0%');
  expect(acceptanceRate(300, 82)).toBe('27.3%');
  expect(acceptanceRate(null, 0)).toBe('不可用');
  expect(acceptanceRate(0, undefined)).toBe('不可用');
});

it('displays actor nickname with username and user-ID fallbacks and gates error resolve controls by monitor:manage', async () => {
  api.getSystemHealth.mockResolvedValue(healthy);
  const viewer = await mountDashboard(3, ['monitor:view']);
  await vi.waitFor(() => expect(viewer.page.textContent).toContain('爱丽丝'));
  expect(viewer.page.textContent).toContain('题目 #1001 A+B Problem');
  expect(viewer.page.textContent).toContain('测试点 #12');
  expect(viewer.page.textContent).toContain('bob_u');
  expect(viewer.page.textContent).toContain('用户 #9');
  expect(viewer.page.querySelector('[aria-label="标记错误 100 为已解决"]')).toBeNull();
  control('查看错误 100', viewer.page).click();
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeTruthy());
  expect(document.querySelector('[aria-label="详情中标记错误 100 为已解决"]')).toBeNull();
  app?.unmount();
  root?.remove();

  const manager = await mountDashboard(2, ['monitor:view', 'monitor:manage']);
  const resolveBtn = await vi.waitFor(() => control('标记错误 100 为已解决', manager.page));
  api.listMonitorErrors.mockResolvedValueOnce({
    items: [{ ...manager.errors[0]!, is_resolved: true }, manager.errors[1]!],
    has_more: false,
  });
  resolveBtn.click();
  await vi.waitFor(() => {
    expect(api.resolveMonitorError).toHaveBeenCalledWith(100, true, expect.anything());
    expect(manager.page.querySelector('[aria-label="标记错误 100 为未解决"]')).toBeTruthy();
  });

  control('查看错误 101', manager.page).click();
  const detailResolve = await vi.waitFor(() => control('详情中标记错误 101 为已解决', document));
  api.getMonitorError.mockResolvedValueOnce({
    ...manager.errors[1]!,
    is_resolved: true,
    detail: '详细信息 101',
  });
  detailResolve.click();
  await vi.waitFor(() => {
    expect(api.resolveMonitorError).toHaveBeenCalledWith(101, true, expect.anything());
    expect(document.querySelector('[aria-label="详情中标记错误 101 为未解决"]')).toBeTruthy();
  });
});

it('opens the clarification dialog directly when clicking an active contest on the dashboard', async () => {
  contestApi.getContest.mockResolvedValue({
    id: 42,
    title: '校内热身赛',
    can_manage: false,
  });
  api.getSystemHealth.mockResolvedValue(healthy);
  const { page } = await mountDashboard(0, ['monitor:view', 'contest:update:all']);
  await vi.waitFor(() => expect(page.textContent).toContain('PostgreSQL'));
  api.getMonitorOverview.mockResolvedValue({
    ...overview,
    summary: { ...overview.summary, active_contest_count: 1 },
    active_contests: [
      {
        contest_id: 42,
        title: '校内热身赛',
        end_time: createdAt,
        remaining_secs: 1200,
        pending_submissions: 2,
        unread_clarifications: 3,
      },
    ],
  });
  control('刷新仪表盘', page).click();
  const openBtn = await vi.waitFor(() => control('打开 校内热身赛 的答疑框', page));
  openBtn.click();
  await vi.waitFor(() => {
    const dialog = document.querySelector('[role="dialog"]');
    expect(dialog?.textContent).toContain('校内热身赛 · 答疑');
    expect(dialog?.textContent).toContain('当前账号无权管理该比赛的答疑');
  });
  expect(contestApi.getContest).toHaveBeenCalledWith(42, expect.anything());
});
