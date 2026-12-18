import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h } from 'vue';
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
    perms: [],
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
  vi.clearAllMocks();
});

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
  let dashboard: ReturnType<typeof useAdminDashboard> | undefined;
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: { render: () => h('div') } }],
  });
  await router.push('/');

  app = createApp({
    setup() {
      dashboard = useAdminDashboard();
      return () => h('div');
    },
  });
  app.provide(authSessionKey, createAuthSession(authApi));
  app.use(router);
  root = document.createElement('div');
  document.body.append(root);
  app.mount(root);

  await vi.waitFor(() => expect(dashboard?.overview.error.value).toContain('请求结果未确认'));

  expect(dashboard?.system.data.value?.postgres.healthy).toBe(true);
  expect(dashboard?.errors.error.value).toContain('请求结果未确认');
  expect(dashboard?.operations.data.value?.items).toEqual([]);
});
