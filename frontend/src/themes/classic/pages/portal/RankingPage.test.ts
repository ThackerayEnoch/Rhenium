import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { RankingPage as Ranking } from '@/features/portal/api';
import RankingPage from './RankingPage.vue';

const fetchRanking = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchRanking.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

function deferredResponse() {
  let resolve: (result: Response) => void = () => {};
  let reject: (reason: Error) => void = () => {};
  const promise = new Promise<Response>((release, fail) => {
    resolve = release;
    reject = fail;
  });
  return { promise, resolve, reject };
}

function rankResponse(page: number, total = 60) {
  const row = {
    rank: (page - 1) * 20 + 1,
    id: page,
    nickname: `Candidate ${page}`,
    avatar_url: page === 1 ? '/api/uploads/avatar/candidate.png' : null,
    solved_count: 9,
    submission_count: 20,
    ac_count: 10,
    last_solved_at: '2026-12-20T10:00:00Z',
    roles: [{ code: 'sysadmin', name: '管理员' }],
    is_admin: true,
  };
  const data: Ranking = { items: [row], total, page, page_size: 20 };
  return Response.json({ code: 'OK', data });
}

async function mountRanking(currentUserId?: number) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/ranking', component: RankingPage },
      { path: '/users/:userId', component: { render: () => null } },
    ],
  });
  await router.push('/ranking');
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp(RankingPage).use(router).use(PrimeVue).use(ToastService);
  if (currentUserId !== undefined) {
    const auth = createAuthSession(authApi);
    auth.state.status = 'authenticated';
    auth.state.user = {
      id: currentUserId,
      username: 'current-user',
      nickname: `Candidate ${currentUserId}`,
      roles: [],
      password_initialized: true,
      perms: [],
    };
    app.provide(authSessionKey, auth);
  }
  const toast = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);
  return { page, router, toast };
}

function selectPage(page: HTMLElement, target: number) {
  const button = [...page.querySelectorAll<HTMLButtonElement>('.p-paginator-page')].find(
    (control) => control.textContent?.trim() === String(target),
  );
  if (!button) throw new Error(`Missing page ${target}`);
  button.click();
}

it('renders ranked public profiles and metrics with PrimeVue without legacy role badges', async () => {
  fetchRanking.mockResolvedValueOnce(rankResponse(1));
  const { page } = await mountRanking();
  expect(page.querySelector('.p-skeleton')).not.toBeNull();
  await vi.waitFor(() =>
    expect(page.querySelector('.p-datatable tbody')?.textContent).toContain('Candidate 1'),
  );
  expect(page.querySelector('tbody .p-tag .pi-trophy')).not.toBeNull();
  expect(page.querySelector('a[href="/users/1"] .p-avatar img')).not.toBeNull();
  expect(page.querySelector('tbody [role="progressbar"]')?.getAttribute('aria-valuenow')).toBe(
    '50',
  );
  expect(page.querySelector('time')?.dateTime).toBe('2026-12-20T10:00:00Z');
  expect(page.textContent).not.toMatch(/@|角色|管理员|sysadmin/);
  expect(page.querySelector('section')?.classList.contains('w-full')).toBe(true);
});

it.each(['success', 'error', 'while page 3 loads'])(
  'ignores a superseded page 2 response (%s)',
  async (outcome) => {
    const second = deferredResponse();
    const third = deferredResponse();
    fetchRanking
      .mockResolvedValueOnce(rankResponse(1))
      .mockReturnValueOnce(second.promise)
      .mockReturnValueOnce(third.promise);
    const { page, router, toast } = await mountRanking();
    await vi.waitFor(() => expect(page.textContent).toContain('Candidate 1'));
    selectPage(page, 2);
    await vi.waitFor(() => expect(fetchRanking).toHaveBeenCalledTimes(2));
    selectPage(page, 3);
    await vi.waitFor(() => expect(fetchRanking).toHaveBeenCalledTimes(3));
    expect(router.currentRoute.value.fullPath).toBe('/ranking?page=3');
    expect(page.querySelector('section')?.getAttribute('aria-busy')).toBe('true');

    if (outcome !== 'while page 3 loads') {
      third.resolve(rankResponse(3));
      await vi.waitFor(() => expect(page.textContent).toContain('Candidate 3'));
    }
    if (outcome === 'error') second.reject(new Error('Stale page 2 failure'));
    else second.resolve(rankResponse(2, 1)); // This would redirect the current page to 1.
    await new Promise((resolve) => setTimeout(resolve, 0));
    if (outcome === 'while page 3 loads') {
      expect(page.querySelector('section')?.getAttribute('aria-busy')).toBe('true');
      third.resolve(rankResponse(3));
      await vi.waitFor(() => expect(page.textContent).toContain('Candidate 3'));
    }

    expect(router.currentRoute.value.fullPath).toBe('/ranking?page=3');
    expect(page.querySelector('section')?.getAttribute('aria-busy')).toBe('false');
    expect(page.querySelector('tbody')?.textContent).toContain('Candidate 3');
    expect(page.textContent).not.toMatch(/Candidate 2|重试/);
    expect(toast).not.toHaveBeenCalled();
    expect(fetchRanking).toHaveBeenCalledTimes(3);
  },
);

it('highlights the current signed-in user row and renders my-rank card without leaking username', async () => {
  fetchRanking.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/api/users/1') {
      return Response.json({
        code: 'OK',
        data: {
          id: 1,
          username: 'current-user',
          nickname: 'Candidate 1',
          avatar_url: null,
          email: null,
          profile: {},
          roles: [{ code: 'sysadmin', name: '管理员' }],
          stats: {
            rank: 21,
            solved_count: 9,
            submission_count: 20,
            ac_count: 10,
            last_solved_at: '2026-12-20T10:00:00Z',
          },
          created_at: '2026-01-01T00:00:00Z',
        },
      });
    }
    const pageNum = Number(url.searchParams.get('page') ?? 1);
    return rankResponse(pageNum);
  });

  const { page, router } = await mountRanking(1);
  await vi.waitFor(() =>
    expect(page.querySelector('.p-datatable tbody')?.textContent).toContain('Candidate 1'),
  );
  const row = page.querySelector<HTMLTableRowElement>('.p-datatable tbody tr');
  expect(row?.textContent).toContain('我');
  expect(row?.className).toContain('bg-emerald-500');
  await vi.waitFor(() => expect(page.textContent).toContain('#21'));
  expect(page.textContent).not.toMatch(/current-user|@|管理员|sysadmin/);

  const locateButton = [...page.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '定位我',
  );
  expect(locateButton).toBeTruthy();
  locateButton?.click();
  await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/ranking?page=2'));
});
