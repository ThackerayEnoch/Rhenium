import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { Language } from '@/features/submissions/api';
import ContestForm from './ContestForm.vue';

vi.mock('md-editor-v3', () => ({ MdEditor: { render: () => null }, config: vi.fn() }));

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

it('labels the allowed contest language checkbox and shows its original description', async () => {
  const languages: Language[] = [
    { id: 17, name: 'C 11 With O2', description: '编译优化 -O2', is_spj: false, sort_order: 0 },
  ];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname !== '/api/languages') throw new Error(`Unexpected request: ${pathname}`);
    return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: languages });
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: ContestForm }],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'editor',
    nickname: 'Editor',
    password_initialized: true,
    roles: [],
    perms: ['contest:create'],
  };

  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(ContestForm)
    .use(router)
    .use(ToastService)
    .use(PrimeVue)
    .provide(authSessionKey, auth);
  app.mount(container);

  const label = await vi.waitFor(() => {
    const element = container.querySelector('#contest-languages label[for="language-17"]');
    if (!element) throw new Error('Missing language label');
    return element;
  });
  expect(container.querySelector<HTMLInputElement>('#language-17')?.checked).toBe(true);
  label.dispatchEvent(new MouseEvent('mouseenter'));
  await vi.waitFor(() =>
    expect(document.querySelector('[role="tooltip"]')?.textContent).toBe('编译优化 -O2'),
  );
  label.dispatchEvent(new MouseEvent('mouseleave'));
  expect(label.textContent?.trim()).toBe('C With O2');
});
