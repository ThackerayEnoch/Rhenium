import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, ref, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import { useAdminContestStatistics } from './contestStatistics';

const fetchStats = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});
let app: App | undefined;

afterEach(() => {
  app?.unmount();
  fetchStats.mockReset();
});
afterAll(() => vi.unstubAllGlobals());

function envelope(data: unknown) {
  return Response.json({ code: 'OK', message: 'OK', trace_id: 'statistics', data });
}

async function mount(id: ReturnType<typeof ref<number>>) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: { render: () => null } }],
  });
  await router.push('/');
  const session = createAuthSession(authApi);
  let view: ReturnType<typeof useAdminContestStatistics> | undefined;
  app = createApp({
    setup() {
      view = useAdminContestStatistics(id);
      return () => null;
    },
  })
    .use(router)
    .use(ToastService)
    .provide(authSessionKey, session);
  app.mount(document.createElement('div'));
  if (!view) throw new Error('Missing statistics state');
  return view;
}

it('discards late student pages when switching contests and loading a newer page', async () => {
  const id = ref(42);
  const pending = new Map<string, (value: Response) => void>();
  const studentUrls: string[] = [];
  fetchStats.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    if (!url.pathname.endsWith('/students')) {
      return envelope({
        can_view_student_statistics: !url.pathname.includes('/43/'),
        problems: [],
      });
    }
    expect(request.cache).toBe('no-store');
    const key = `${url.pathname.split('/')[4]}:${url.searchParams.get('page')}`;
    studentUrls.push(key);
    return new Promise<Response>((resolve) => pending.set(key, resolve));
  });
  const view = await mount(id);
  await vi.waitFor(() => expect(studentUrls).toContain('42:1'));
  const second = view.setStudentPage(2);
  const third = view.setStudentPage(3);
  await vi.waitFor(() => expect(studentUrls).toContain('42:3'));
  pending.get('42:3')?.(envelope({ page: 3, items: [{ user_id: 3 }] }));
  await third;
  expect(view.students.data.value?.items[0]?.user_id).toBe(3);
  pending.get('42:2')?.(envelope({ page: 2, items: [{ user_id: 2 }] }));
  await second;
  expect(view.students.data.value?.items[0]?.user_id).toBe(3);

  id.value = 43;
  expect(view.students.data.value).toBeUndefined();
  await vi.waitFor(() =>
    expect(view.statistics.data.value?.can_view_student_statistics).toBe(false),
  );
  pending.get('42:1')?.(envelope({ page: 1, items: [{ user_id: 1 }] }));
  await vi.waitFor(() => expect(view.students.data.value).toBeUndefined());
  expect(view.page.value).toBe(1);
  expect(studentUrls).toEqual(['42:1', '42:2', '42:3']);
});
