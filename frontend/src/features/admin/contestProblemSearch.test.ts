import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import { useAdminContestProblemSearch } from './contestProblemSearch';

const fetchCatalog = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

let app: App | undefined;

afterEach(() => {
  app?.unmount();
  fetchCatalog.mockReset();
});
afterAll(() => vi.unstubAllGlobals());

async function setup(permissions: string[]) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: { render: () => null } }],
  });
  await router.push('/');
  const session = createAuthSession(authApi);
  session.state.status = 'authenticated';
  session.state.user = {
    id: 7,
    username: 'reader',
    nickname: 'Reader',
    roles: [],
    perms: permissions,
    password_initialized: true,
  };
  const requests: URL[] = [];
  fetchCatalog.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    requests.push(url);
    const data =
      url.pathname === '/api/tags'
        ? []
        : { items: [], page: Number(url.searchParams.get('page')), page_size: 20, total: 0 };
    return Response.json({ code: 'OK', message: 'OK', trace_id: 'picker', data });
  });

  let search: ReturnType<typeof useAdminContestProblemSearch> | undefined;
  app = createApp({
    setup() {
      search = useAdminContestProblemSearch();
      return () => null;
    },
  })
    .use(router)
    .use(ToastService)
    .provide(authSessionKey, session);
  app.mount(document.createElement('div'));
  if (!search) throw new Error('Contest picker failed to start');

  function latestQuery(endpoint: string) {
    const last = requests.filter((url) => url.pathname === endpoint).at(-1);
    if (!last) throw new Error(`No requests to ${endpoint}`);
    return Object.fromEntries(last.searchParams);
  }
  return { search, requests, latestQuery };
}

it('uses the public catalog without the administrative read permission', async () => {
  const { search, requests, latestQuery } = await setup(['contest:create']);
  expect(search.canSearchOwn.value).toBe(false);
  search.own.value = true;
  search.keyword.value = '  loops  ';
  await search.search();
  await search.setPage(2);
  expect(latestQuery('/api/problems')).toEqual({ page: '2', page_size: '20', keyword: 'loops' });
  expect(requests.every((url) => url.pathname !== '/api/admin/problems')).toBe(true);
});

it('keeps submitted filters when paging and resets the page on filter changes', async () => {
  const { search, latestQuery } = await setup(['contest:create', 'problem:view:all']);
  const endpoint = '/api/admin/problems';
  expect(search.canSearchOwn.value).toBe(true);
  await search.setPage(3);
  search.keyword.value = ' graph ';
  await search.search();
  expect(latestQuery(endpoint)).toEqual({ page: '1', page_size: '20', keyword: 'graph' });

  await search.setPage(2);
  search.tagId.value = 9;
  await vi.waitFor(() =>
    expect(latestQuery(endpoint)).toEqual({
      page: '1',
      page_size: '20',
      keyword: 'graph',
      tag_id: '9',
    }),
  );
  await search.setPage(3);
  expect(latestQuery(endpoint)).toEqual({
    page: '3',
    page_size: '20',
    keyword: 'graph',
    tag_id: '9',
  });

  search.own.value = true;
  await vi.waitFor(() =>
    expect(latestQuery(endpoint)).toEqual({
      page: '1',
      page_size: '20',
      keyword: 'graph',
      tag_id: '9',
      created_by: '7',
    }),
  );
  await search.setPage(2);
  expect(latestQuery(endpoint)).toMatchObject({
    page: '2',
    keyword: 'graph',
    tag_id: '9',
    created_by: '7',
  });
  search.own.value = false;
  await vi.waitFor(() =>
    expect(latestQuery(endpoint)).toEqual({
      page: '1',
      page_size: '20',
      keyword: 'graph',
      tag_id: '9',
    }),
  );
});
