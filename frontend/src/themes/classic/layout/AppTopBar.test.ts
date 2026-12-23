import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import AppTopBar from './AppTopBar.vue';

let app: App | undefined;

afterEach(() => {
  app?.unmount();
  vi.unstubAllGlobals();
});

it.each([true, false])('places ranking after feedback with admin access %s', async (canManage) => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => Response.json({ code: 'OK', data: {} })),
  );
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      ...['/', '/problems', '/submissions', '/contests', '/issues', '/ranking'].map((path) => ({
        path,
        component: placeholder,
      })),
      { path: '/admin', name: 'AdminDashboard', component: placeholder },
    ],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 1,
    nickname: 'Reader',
    username: 'reader',
    password_initialized: true,
    roles: [],
    perms: canManage ? ['monitor:view'] : [],
  };
  const root = document.createElement('div');
  app = createApp(AppTopBar).use(router).use(PrimeVue).provide(authSessionKey, auth);
  app.mount(root);

  const links = [...root.querySelectorAll('a[data-pc-section="itemlink"]')];
  expect(links.map((link) => link.textContent?.trim())).toEqual([
    '首页',
    '题目',
    '评测',
    '比赛',
    '反馈',
    '排行榜',
    ...(canManage ? ['管理'] : []),
  ]);
  expect(root.querySelector('a[href="/ranking"] .pi-chart-bar')).not.toBeNull();
  if (!canManage) {
    const rankItem = root.querySelector('a[href="/ranking"]')?.closest('li');
    expect(rankItem?.nextElementSibling?.getAttribute('aria-hidden')).toBe('true');
  }
});
