import { apiClient } from '@/api/client';
import ToastService from 'primevue/toastservice';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h } from 'vue';
import { ApiError } from '@/api/errors';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { AuthApi } from '@/features/auth/session';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import { useAdminDashboard } from './monitor';

const monitorApi = vi.hoisted(() => ({
  getMonitorOverview: vi.fn(),
  getSystemHealth: vi.fn(),
  getMonitorError: vi.fn(),
  listMonitorErrors: vi.fn(),
  listOperationLogs: vi.fn(),
  listStuckSubmissions: vi.fn(),
}));

vi.mock('./monitorApi', () => monitorApi);

const authApi: AuthApi = {
  getCurrentUser: vi.fn(async () => {
    throw new Error('not used');
  }),
  login: vi.fn(async () => ({
    id: 1,
    username: 'admin',
    nickname: 'Admin',
    password_initialized: true,
    roles: [],
    perms: ['monitor:view'],
  })),
  register: vi.fn(async () => undefined),
  logout: vi.fn(async () => undefined),
  firstPassword: vi.fn(async () => undefined),
  changePassword: vi.fn(async () => undefined),
};

let app: ReturnType<typeof createApp> | undefined;
let root: HTMLDivElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  app = undefined;
  root = undefined;
  vi.restoreAllMocks();
  vi.resetAllMocks();
  vi.useRealTimers();
});

async function mountDashboard() {
  let dashboard: ReturnType<typeof useAdminDashboard> | undefined;
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { render: () => h('div') } },
      { name: 'Login', path: '/login', component: { render: () => h('div') } },
    ],
  });
  await router.push('/');

  app = createApp({
    setup() {
      dashboard = useAdminDashboard();
      return () => h('div');
    },
  });
  const auth = createAuthSession(authApi);
  await auth.login({ username: 'admin', password: 'fixture' });
  app.provide(authSessionKey, auth);
  app.use(router).use(ToastService);
  root = document.createElement('div');
  document.body.append(root);
  app.mount(root);

  if (!dashboard) throw new Error('Dashboard did not mount');
  return { dashboard, auth, router };
}

it('keeps monitor panels independent when one endpoint fails', async () => {
  monitorApi.getMonitorOverview.mockRejectedValue(new Error('overview unavailable'));
  monitorApi.getSystemHealth.mockResolvedValue({
    postgres: { healthy: true },
    redis: { healthy: true },
    rabbitmq: { healthy: true, queues: [], dlq_messages_total: 0 },
    storage: {
      healthy: true,
      testcases_bytes: 0,
      testcases_files: 0,
      truncated: false,
      uploads_bytes: 0,
      uploads_files: 0,
    },
    judgers: [],
    api: { db_pool_idle: 1, db_pool_size: 1, metrics: {}, uptime_secs: 10 },
  });
  monitorApi.listMonitorErrors.mockRejectedValue(new Error('error log unavailable'));
  monitorApi.listOperationLogs.mockResolvedValue({ items: [], has_more: false });
  const { dashboard } = await mountDashboard();

  await vi.waitFor(() => expect(dashboard.overview.error.value).toContain('请求结果未确认'));

  expect(dashboard.system.data.value?.postgres.healthy).toBe(true);
  expect(dashboard.errors.error.value).toContain('请求结果未确认');
  expect(dashboard.operations.data.value?.items).toEqual([]);
});

it('retains the latest same-session health after a failed refresh', async () => {
  monitorApi.getSystemHealth
    .mockResolvedValueOnce({ postgres: { healthy: true } })
    .mockRejectedValueOnce(new Error('offline'));
  const { dashboard } = await mountDashboard();
  await vi.waitFor(() => expect(dashboard.system.data.value?.postgres.healthy).toBe(true));

  await dashboard.system.load();

  expect(dashboard.system.error.value).toBeTruthy();
  expect(dashboard.system.data.value?.postgres.healthy).toBe(true);
  expect(dashboard.system.stale.value).toBe(true);
});

it('clears all protected data after a 403 and ignores a pending success', async () => {
  let finishOperations: (value: unknown) => void = () => undefined;
  monitorApi.listOperationLogs.mockReturnValue(
    new Promise((resolve) => {
      finishOperations = resolve;
    }),
  );
  monitorApi.getSystemHealth.mockResolvedValue({ postgres: { healthy: true } });
  monitorApi.getMonitorOverview.mockRejectedValue(new ApiError(403, 'PERM_FORBIDDEN'));
  const { dashboard } = await mountDashboard();
  await vi.waitFor(() => expect(dashboard.denied.value).toBe(true));

  finishOperations({ items: [{ id: 10, summary: 'protected' }] });
  await Promise.resolve();

  expect(dashboard.system.data.value).toBeUndefined();
  expect(dashboard.operations.data.value).toBeUndefined();
  expect(dashboard.diagnostic.value).toBeUndefined();
});

it('clears data across identity changes and only presents the new session results', async () => {
  let finishOldRequest: (value: unknown) => void = () => undefined;
  monitorApi.getMonitorOverview
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finishOldRequest = resolve;
      }),
    )
    .mockResolvedValueOnce({ summary: { total_users: 12 } });
  const { dashboard, auth } = await mountDashboard();
  const oldUser = auth.state.user;
  if (!oldUser) throw new Error('Fixture login failed');
  auth.state.user = { ...oldUser, id: 19 };

  await vi.waitFor(() => expect(dashboard.overview.data.value?.summary.total_users).toBe(12));
  finishOldRequest({ summary: { total_users: 65 } });
  await Promise.resolve();

  expect(dashboard.overview.data.value?.summary.total_users).toBe(12);
  auth.state.user.perms = [];
  expect(dashboard.denied.value).toBe(true);
  expect(dashboard.overview.data.value).toBeUndefined();
});

it('does not let an error response reopen or replace a newer diagnostic', async () => {
  let finishOlderError: (value: unknown) => void = () => undefined;
  monitorApi.getMonitorError
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finishOlderError = resolve;
      }),
    )
    .mockResolvedValueOnce({ id: 52, detail: 'current detail' });
  const { dashboard } = await mountDashboard();

  dashboard.openDiagnostic(51);
  dashboard.closeDiagnostic();
  dashboard.openDiagnostic(52);
  await vi.waitFor(() => expect(dashboard.errorDetail.data.value?.id).toBe(52));
  finishOlderError({ id: 51, detail: 'old detail' });
  await Promise.resolve();

  expect(dashboard.diagnostic.value).toBe(52);
  expect(dashboard.errorDetail.data.value?.detail).toBe('current detail');
  expect(monitorApi.listStuckSubmissions).not.toHaveBeenCalled();
});

it('polls only visible overview and system resources and deduplicates in-flight reads', async () => {
  vi.useFakeTimers();
  vi.spyOn(document, 'hidden', 'get').mockReturnValue(false);
  monitorApi.getMonitorOverview.mockResolvedValue({ summary: { today_submissions: 1 } });
  monitorApi.getSystemHealth.mockResolvedValue({ postgres: { healthy: true } });
  const { dashboard } = await mountDashboard();
  await vi.advanceTimersByTimeAsync(0);

  monitorApi.getSystemHealth.mockImplementation(() => new Promise(() => undefined));
  await vi.advanceTimersByTimeAsync(30_000);
  expect(monitorApi.getMonitorOverview).toHaveBeenCalledTimes(2);
  expect(monitorApi.getSystemHealth).toHaveBeenCalledTimes(2);
  await dashboard.system.load();
  expect(monitorApi.getSystemHealth).toHaveBeenCalledTimes(2);

  vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
  await vi.advanceTimersByTimeAsync(31_000);
  expect(monitorApi.getMonitorOverview).toHaveBeenCalledTimes(2);
  vi.spyOn(document, 'hidden', 'get').mockReturnValue(false);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(monitorApi.getMonitorOverview).toHaveBeenCalledTimes(3);
  expect(dashboard.system.stale.value).toBe(true);
  expect(monitorApi.listMonitorErrors).toHaveBeenCalledTimes(1);
  expect(monitorApi.listOperationLogs).toHaveBeenCalledTimes(1);
});

it('hides old local-day values at midnight and drops a response for the old timezone', async () => {
  vi.useFakeTimers();
  vi.spyOn(document, 'hidden', 'get').mockReturnValue(false);
  const offset = vi.spyOn(Date.prototype, 'getTimezoneOffset').mockReturnValue(0);
  vi.setSystemTime(new Date(2026, 11, 21, 23, 59, 58));
  let finishPreviousZone: (value: unknown) => void = () => undefined;
  monitorApi.getMonitorOverview
    .mockResolvedValueOnce({
      summary: { today_submissions: 8 },
      hourly_trend: [{ submissions: 2 }],
    })
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finishPreviousZone = resolve;
      }),
    )
    .mockResolvedValueOnce({ summary: { today_submissions: 0 } });
  const { dashboard } = await mountDashboard();
  await vi.advanceTimersByTimeAsync(0);
  expect(dashboard.isToday.value).toBe(true);

  await vi.advanceTimersByTimeAsync(3000);
  expect(dashboard.isToday.value).toBe(false);
  expect(dashboard.overview.data.value?.hourly_trend[0]?.submissions).toBe(2);
  offset.mockReturnValue(-480);
  await vi.advanceTimersByTimeAsync(1000);
  finishPreviousZone({ summary: { today_submissions: 9 } });
  await vi.advanceTimersByTimeAsync(0);

  expect(monitorApi.getMonitorOverview).toHaveBeenLastCalledWith(480, apiClient);
  expect(dashboard.isToday.value).toBe(true);
  expect(dashboard.overview.data.value?.summary.today_submissions).toBe(0);
});

it('clears protected data and returns to login when a refresh gets a 401', async () => {
  monitorApi.getSystemHealth
    .mockResolvedValueOnce({ postgres: { healthy: true } })
    .mockRejectedValueOnce(new ApiError(401, 'AUTH_UNAUTHORIZED'));
  const { dashboard, auth, router } = await mountDashboard();
  await vi.waitFor(() => expect(dashboard.system.data.value?.postgres.healthy).toBe(true));

  await dashboard.system.load();

  expect(dashboard.system.data.value).toBeUndefined();
  expect(auth.state.status).toBe('anonymous');
  await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('Login'));
  expect(router.currentRoute.value.query.redirect).toBe('/');
});
