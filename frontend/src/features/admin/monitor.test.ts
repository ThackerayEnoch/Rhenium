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
  resolveMonitorError: vi.fn(),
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

async function mountDashboard(perms: string[] = ['monitor:view']) {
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
  if (auth.state.user) auth.state.user.perms = [...perms];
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

it('invalidates stale pre-PATCH GETs, enforces per-ID single-flight, and converges list, detail, overview, and operations', async () => {
  let resolveStaleErrors: (value: unknown) => void = () => undefined;
  let resolveStaleOverview: (value: unknown) => void = () => undefined;
  let resolveStaleOps: (value: unknown) => void = () => undefined;
  let resolveStaleDetail: (value: unknown) => void = () => undefined;
  let finishPatch: (value: unknown) => void = () => undefined;

  monitorApi.getMonitorOverview
    .mockResolvedValueOnce({ summary: { unresolved_error_count: 2 } })
    .mockReturnValueOnce(
      new Promise((resolve) => {
        resolveStaleOverview = resolve;
      }),
    )
    .mockResolvedValueOnce({ summary: { unresolved_error_count: 1 } });
  monitorApi.getSystemHealth.mockResolvedValue({ postgres: { healthy: true } });
  monitorApi.listMonitorErrors
    .mockResolvedValueOnce({ items: [{ id: 10, is_resolved: false }], has_more: false })
    .mockReturnValueOnce(
      new Promise((resolve) => {
        resolveStaleErrors = resolve;
      }),
    )
    .mockResolvedValueOnce({ items: [{ id: 10, is_resolved: true }], has_more: false });
  monitorApi.listOperationLogs
    .mockResolvedValueOnce({ items: [], has_more: false })
    .mockReturnValueOnce(
      new Promise((resolve) => {
        resolveStaleOps = resolve;
      }),
    )
    .mockResolvedValueOnce({ items: [{ id: 99, summary: '标记错误已解决' }], has_more: false });
  monitorApi.getMonitorError
    .mockReturnValueOnce(
      new Promise((resolve) => {
        resolveStaleDetail = resolve;
      }),
    )
    .mockResolvedValueOnce({ id: 10, is_resolved: true, detail: 'resolved detail' });
  monitorApi.resolveMonitorError.mockReturnValueOnce(
    new Promise((resolve) => {
      finishPatch = resolve;
    }),
  );

  const { dashboard } = await mountDashboard(['monitor:view', 'monitor:manage']);
  await vi.waitFor(() => expect(dashboard.errors.data.value?.items[0]?.id).toBe(10));

  // Trigger in-flight GETs across overview, errors, operations, and detail before PATCH finishes.
  void dashboard.refresh();
  dashboard.openDiagnostic(10);

  // Double-click same ID -> strictly one PATCH call.
  const firstCall = dashboard.setErrorResolved(10, true);
  const secondCall = dashboard.setErrorResolved(10, true);
  expect(monitorApi.resolveMonitorError).toHaveBeenCalledTimes(1);

  finishPatch({ id: 10, is_resolved: true });
  await Promise.all([firstCall, secondCall]);

  // Late pre-PATCH GETs resolve AFTER PATCH and must be ignored.
  resolveStaleErrors({ items: [{ id: 10, is_resolved: false }], has_more: false });
  resolveStaleOverview({ summary: { unresolved_error_count: 2 } });
  resolveStaleOps({ items: [], has_more: false });
  resolveStaleDetail({ id: 10, is_resolved: false, detail: 'stale detail' });

  await vi.waitFor(() => {
    expect(dashboard.errors.data.value?.items[0]?.is_resolved).toBe(true);
    expect(dashboard.errorDetail.data.value?.is_resolved).toBe(true);
    expect(dashboard.overview.data.value?.summary.unresolved_error_count).toBe(1);
    expect(dashboard.operations.data.value?.items[0]?.id).toBe(99);
  });
});

it('prevents detail A->B pollution, rejects fake success on failure, and ignores late PATCH after permission loss', async () => {
  let finishA: (value: unknown) => void = () => undefined;
  monitorApi.getMonitorOverview.mockResolvedValue({ summary: { unresolved_error_count: 2 } });
  monitorApi.getSystemHealth.mockResolvedValue({ postgres: { healthy: true } });
  monitorApi.listMonitorErrors.mockResolvedValue({
    items: [
      { id: 1, is_resolved: false },
      { id: 2, is_resolved: false },
    ],
    has_more: false,
  });
  monitorApi.listOperationLogs.mockResolvedValue({ items: [], has_more: false });
  monitorApi.getMonitorError
    .mockResolvedValueOnce({ id: 1, is_resolved: false, detail: 'A' })
    .mockResolvedValueOnce({ id: 2, is_resolved: false, detail: 'B' });
  monitorApi.resolveMonitorError
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finishA = resolve;
      }),
    )
    .mockRejectedValueOnce(new Error('network fail'));

  const { dashboard, auth } = await mountDashboard(['monitor:view', 'monitor:manage']);
  await vi.waitFor(() => expect(dashboard.errors.data.value?.items).toHaveLength(2));

  dashboard.openDiagnostic(1);
  await vi.waitFor(() => expect(dashboard.errorDetail.data.value?.id).toBe(1));
  const pendingA = dashboard.setErrorResolved(1, true);
  // Switch detail A -> B while A's PATCH is still in flight.
  dashboard.openDiagnostic(2);
  await vi.waitFor(() => expect(dashboard.errorDetail.data.value?.id).toBe(2));

  finishA({ id: 1, is_resolved: true });
  await pendingA;
  expect(dashboard.diagnostic.value).toBe(2);
  expect(dashboard.errorDetail.data.value).toMatchObject({ id: 2, is_resolved: false });

  // Failure must not fake resolved state.
  await dashboard.setErrorResolved(2, true);
  expect(dashboard.errors.data.value?.items.find((x) => x.id === 2)?.is_resolved).toBe(false);
  expect(dashboard.errorDetail.data.value?.is_resolved).toBe(false);

  // Permission loss while PATCH is in flight discards late success without backfilling.
  let finishLate: (value: unknown) => void = () => undefined;
  monitorApi.resolveMonitorError.mockReturnValueOnce(
    new Promise((resolve) => {
      finishLate = resolve;
    }),
  );
  const late = dashboard.setErrorResolved(2, true);
  if (auth.state.user) auth.state.user.perms = [];
  finishLate({ id: 2, is_resolved: true });
  await late;
  expect(dashboard.denied.value).toBe(true);
  expect(dashboard.errors.data.value).toBeUndefined();
});

it('invalidates in-flight writes when monitor:manage is revoked or re-granted while keeping monitor:view data and newer locks intact', async () => {
  monitorApi.getMonitorOverview.mockResolvedValue({ summary: { unresolved_error_count: 1 } });
  monitorApi.getSystemHealth.mockResolvedValue({ postgres: { healthy: true } });
  monitorApi.listMonitorErrors.mockResolvedValue({
    items: [{ id: 10, is_resolved: false }],
    has_more: false,
  });
  monitorApi.listOperationLogs.mockResolvedValue({ items: [], has_more: false });

  let finishRevokedSuccess: (value: unknown) => void = () => undefined;
  let failRevokedError: (reason: unknown) => void = () => undefined;
  let finishOldBeforeRegrant: (value: unknown) => void = () => undefined;
  let finishNewAfterRegrant: (value: unknown) => void = () => undefined;
  monitorApi.resolveMonitorError
    .mockReturnValueOnce(new Promise((r) => (finishRevokedSuccess = r)))
    .mockReturnValueOnce(new Promise((_, rej) => (failRevokedError = rej)))
    .mockReturnValueOnce(new Promise((r) => (finishOldBeforeRegrant = r)))
    .mockReturnValueOnce(new Promise((r) => (finishNewAfterRegrant = r)));

  const { dashboard, auth } = await mountDashboard(['monitor:view', 'monitor:manage']);
  const toast = vi.spyOn(app!.config.globalProperties.$toast, 'add');
  await vi.waitFor(() => expect(dashboard.errors.data.value?.items[0]?.id).toBe(10));
  const initialErrorsCalls = monitorApi.listMonitorErrors.mock.calls.length;

  // Case 1: revoke monitor:manage while keeping monitor:view -> delayed success ignored & readable data kept
  const p1 = dashboard.setErrorResolved(10, true);
  auth.state.user!.perms = ['monitor:view'];
  expect(dashboard.denied.value).toBe(false);
  expect(dashboard.errors.data.value?.items[0]?.id).toBe(10);
  finishRevokedSuccess({ id: 10, is_resolved: true });
  await p1;
  expect(dashboard.errors.data.value?.items[0]?.is_resolved).toBe(false);
  expect(monitorApi.listMonitorErrors).toHaveBeenCalledTimes(initialErrorsCalls);
  expect(toast).not.toHaveBeenCalled();

  // Case 2: re-grant then revoke monitor:manage -> delayed failure ignored (no error toast / no wipe)
  auth.state.user!.perms = ['monitor:view', 'monitor:manage'];
  const p2 = dashboard.setErrorResolved(10, true);
  auth.state.user!.perms = ['monitor:view'];
  failRevokedError(new ApiError(403, 'PERM_FORBIDDEN'));
  await p2;
  expect(dashboard.denied.value).toBe(false);
  expect(dashboard.errors.data.value?.items[0]?.id).toBe(10);
  expect(toast).not.toHaveBeenCalled();

  // Case 3: revoke then re-grant monitor:manage; start new PATCH #4; stale PATCH #3 settles -> ignored and does NOT unlock #4
  auth.state.user!.perms = ['monitor:view', 'monitor:manage'];
  const stale = dashboard.setErrorResolved(10, true);
  auth.state.user!.perms = ['monitor:view'];
  auth.state.user!.perms = ['monitor:view', 'monitor:manage'];
  const fresh = dashboard.setErrorResolved(10, true);
  finishOldBeforeRegrant({ id: 10, is_resolved: true });
  await stale;
  expect(dashboard.errors.data.value?.items[0]?.is_resolved).toBe(false);
  expect(dashboard.resolvingErrorIds.value[10]).toBe(true);
  expect(monitorApi.listMonitorErrors).toHaveBeenCalledTimes(initialErrorsCalls);
  // Duplicate click while #4 is still active must remain blocked
  await dashboard.setErrorResolved(10, true);
  expect(monitorApi.resolveMonitorError).toHaveBeenCalledTimes(4);

  monitorApi.listMonitorErrors.mockResolvedValueOnce({
    items: [{ id: 10, is_resolved: true }],
    has_more: false,
  });
  finishNewAfterRegrant({ id: 10, is_resolved: true });
  await fresh;
  await vi.waitFor(() => {
    expect(dashboard.errors.data.value?.items[0]?.is_resolved).toBe(true);
    expect(dashboard.resolvingErrorIds.value[10]).toBeUndefined();
    expect(monitorApi.listMonitorErrors).toHaveBeenCalledTimes(initialErrorsCalls + 1);
  });
});
