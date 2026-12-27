import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import AppTopBar from './AppTopBar.vue';

let app: App | undefined;
let container: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  container?.remove();
  vi.unstubAllGlobals();
});

async function mountTopBar(canManage = false) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => Response.json({ code: 'OK', data: {} })),
  );
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      ...[
        '/',
        '/login',
        '/register',
        '/problems',
        '/submissions',
        '/contests',
        '/issues',
        '/ranking',
        '/users/:userId',
      ].map((path) => ({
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
    avatar_url: null,
    profile: {},
    created_at: '2026-12-23T00:00:00Z',
    updated_at: '2026-12-23T00:00:00Z',
    stats: { ac_count: 0, solved_count: 0, submission_count: 0 },
    roles: canManage ? ['admin'] : ['user'],
    perms: canManage
      ? ['monitor:view']
      : ['user:update:nickname', 'problem:view', 'contest:view', 'notice:view'],
  };
  const root = document.createElement('div');
  container = root;
  document.body.append(root);
  app = createApp(AppTopBar).use(router).use(PrimeVue).provide(authSessionKey, auth);
  app.mount(root);
  return { root, router, auth };
}

it.each([true, false])('places ranking after feedback with admin access %s', async (canManage) => {
  const { root } = await mountTopBar(canManage);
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

it('stops all navigation arrows without cancelling default scrolling and blurs links after navigation', async () => {
  const { root, router } = await mountTopBar();
  const link = root.querySelector<HTMLAnchorElement>('a[href="/ranking"]');
  if (!link) throw new Error('Missing ranking link');
  link.focus();
  const keydown = vi.fn();
  link.addEventListener('keydown', keydown);
  const menuKeydown = vi.fn();
  link.closest('.p-megamenu-root-list')?.addEventListener('keydown', menuKeydown);
  for (const key of ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']) {
    const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
    link.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  }
  expect(keydown).not.toHaveBeenCalled();
  const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
  link.dispatchEvent(tab);
  expect(tab.defaultPrevented).toBe(false);
  expect(menuKeydown).not.toHaveBeenCalled();
  link.click();
  await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/ranking'));
  expect(document.activeElement).toBe(document.body);
  link.focus();
  link.click();
  expect(document.activeElement).toBe(document.body);
  link.focus();
  await router.push('/problems');
  expect(document.activeElement).toBe(document.body);
});

it('uses the avatar safely, falls back after an error and links directly to inline security', async () => {
  const { root, auth } = await mountTopBar();
  const user = auth.state.user;
  if (!user || !('profile' in user)) throw new Error('Missing authenticated profile');
  const trigger = root.querySelector<HTMLButtonElement>('[aria-controls="classic-account-menu"]');
  if (!trigger) throw new Error('Missing account trigger');
  user.avatar_url = 'https://example.com/avatar.png';
  await nextTick();
  expect(trigger.querySelector('.pi-user')).not.toBeNull();
  user.avatar_url = '/api/uploads/avatar/reader.png';
  await nextTick();
  const image = trigger.querySelector('img');
  expect(image?.getAttribute('src')).toBe(user.avatar_url);
  image?.dispatchEvent(new Event('error'));
  await nextTick();
  expect(trigger.querySelector('.pi-user')).not.toBeNull();
  user.avatar_url = '/api/uploads/avatar/reader-new.png';
  await nextTick();
  expect(trigger.querySelector('img')?.getAttribute('src')).toBe(user.avatar_url);
  const menu = root.querySelector('#classic-account-menu');
  expect(menu?.querySelector('strong')?.textContent).toBe('Reader');
  expect(menu?.textContent).toContain('@reader');
  expect(menu?.querySelector('a[href="/users/1?tab=security"]')?.textContent).toContain('安全设置');
  expect(menu?.textContent).not.toContain('个人资料');
});

it('offers no anonymous login or registration links in the account menu', async () => {
  const { root, auth } = await mountTopBar();
  auth.invalidateSession();
  await nextTick();
  root.querySelector<HTMLButtonElement>('[aria-controls="classic-account-menu"]')?.click();
  await nextTick();
  expect(root.querySelector('a[href="/login"], a[href="/register"]')).toBeNull();
  expect(root.querySelector('#classic-account-menu')?.textContent).not.toMatch(/登录|注册/);
});
