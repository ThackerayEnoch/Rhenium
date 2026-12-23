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

async function mountForm(path: string, languages: Language[]) {
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    const detail = {
      id: 4,
      title: '测试比赛',
      start_time: '2026-12-22T12:00:00Z',
      end_time: '2026-12-22T14:00:00Z',
      access_mode: 'public',
      is_visible: true,
      hide_admin_in_rank: false,
      language_ids: [17],
      problems: [],
      collaborators: [],
      can_edit_core: true,
      can_manage: false,
    };
    const data = pathname === '/api/languages' ? languages : detail;
    return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:contestId?', component: ContestForm }],
  });
  await router.push(path);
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
  return container;
}

const optimized: Language = {
  id: 17,
  name: 'C 11 With O2',
  description: '编译优化 -O2',
  is_spj: false,
  sort_order: 0,
};

it('labels the fallback language checkbox and shows its original description', async () => {
  const container = await mountForm('/', [optimized]);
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

it.each([
  { path: '/', selected: ['language-10', 'language-11'] },
  { path: '/4', selected: ['language-17'] },
  { path: '/?copy=4', selected: ['language-17'] },
])(
  'preserves source languages when editing or copying and defaults fresh contests ($path)',
  async ({ path, selected }) => {
    const container = await mountForm(path, [
      { id: 10, name: 'C 11', is_spj: false, sort_order: 0 },
      { id: 11, name: 'C++ 11', is_spj: true, sort_order: 1 },
      optimized,
    ]);
    await vi.waitFor(() => {
      const checked = Array.from(container.querySelectorAll('#contest-languages input:checked'));
      expect(checked.map(({ id }) => id)).toEqual(selected);
    });
  },
);

it('explains visibility and signup for all three access modes', async () => {
  const container = await mountForm('/', []);
  const help = await vi.waitFor(() => {
    const icon = container.querySelector('label .fa-circle-question');
    if (!icon) throw new Error('Missing access help icon');
    return icon;
  });
  help.dispatchEvent(new MouseEvent('mouseenter'));
  await vi.waitFor(() => {
    const tooltip = document.querySelector('[role="tooltip"]')?.textContent;
    expect(tooltip).toContain('公开：比赛可见时');
    expect(tooltip).toContain('不开放自行报名');
    expect(tooltip).toContain('输入密码报名');
  });
  help.dispatchEvent(new MouseEvent('mouseleave'));
});
