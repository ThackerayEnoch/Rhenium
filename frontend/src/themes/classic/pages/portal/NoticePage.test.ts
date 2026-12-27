import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import NoticePage from './NoticePage.vue';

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

it('links the notice publisher name to their public profile page', async () => {
  const notice = {
    id: 12,
    title: '系统维护公告',
    content: '本周日凌晨例行维护。',
    author_id: 42,
    author: { id: 42, username: 'ops_admin', nickname: '运维老师' },
    is_visible: true,
    is_pinned: false,
    pin_priority: 0,
    created_at: '2026-12-26T08:00:00Z',
    updated_at: '2026-12-26T08:00:00Z',
  };
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/notices/12') {
      return Response.json({ code: 'OK', data: notice });
    }
    if (pathname === '/api/notices') {
      return Response.json({ code: 'OK', data: { items: [notice], total: 1 } });
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });

  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/notices/:noticeId', name: 'Notice', component: NoticePage },
      { path: '/users/:userId', name: 'User', component: placeholder },
    ],
  });
  await router.push('/notices/12');
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(NoticePage).use(router).use(PrimeVue).use(ToastService);
  app.mount(container);

  const link = await vi.waitFor(() => {
    const el = container.querySelector<HTMLAnchorElement>('a[href="/users/42"]');
    if (!el) throw new Error('Missing publisher profile link');
    return el;
  });
  expect(link.textContent).toContain('运维老师');
});
