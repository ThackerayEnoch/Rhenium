import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter, RouterView } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import type { components } from '@/api/generated/schema';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { Contest, ContestLineupEntry, ContestProblem } from '@/features/contests/api';
import ContestProblemPage from './ContestProblemPage.vue';
import HomeworkDetail from './homeworkDetail.vue';

vi.mock('../problems/ProblemSubmission.vue', () => ({ default: { render: () => null } }));

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});
const statistics = vi.fn<(contestId: number) => Promise<Response>>();

let app: App | undefined;
let root: HTMLElement | undefined;

function unmount() {
  app?.unmount();
  app = undefined;
  root?.remove();
}

afterEach(() => {
  unmount();
  fetchResponse.mockReset();
  statistics.mockReset();
  vi.useRealTimers();
});

afterAll(() => vi.unstubAllGlobals());

function response(data: unknown) {
  return Response.json({ code: 'OK', data });
}

function overview(id: number): Contest {
  return {
    id,
    title: `比赛 ${id}`,
    creator_id: 5,
    creator_username: 'author',
    creator_nickname: '作者甲',
    access_mode: 'public',
    phase: 'ended',
    start_time: '2026-12-19T08:00:00Z',
    end_time: '2026-12-19T10:00:00Z',
    server_time: '2026-12-21T12:00:00Z',
    updated_at: '2026-12-20T12:34:56Z',
    can_edit_core: false,
    can_manage: false,
    can_join: false,
    is_registered: true,
    is_visible: true,
    has_password: false,
    participant_count: 1,
    problem_count: 2,
    solved_count: 1,
    code_share: false,
    open_case_result: false,
    languages: [],
  };
}

function lineup(id: number): ContestLineupEntry[] {
  return [0, 1].map((seq) => ({
    problem_id: seq + 10,
    display_seq: seq,
    title: `比赛 ${id} 题目 ${seq}`,
    time_limit_ms: 1000,
    memory_limit_mb: 128,
    stack_limit_mb: 64,
    submission_count: 10,
    ac_count: 1,
    progress: 'attempted',
  }));
}

function counts(
  id: number,
  firstAc: number,
): components['schemas']['ContestProblemStatisticsItemDto'][] {
  return lineup(id).map(({ problem_id, display_seq, title }) => ({
    problem_id,
    display_seq,
    title,
    submission_count: 10,
    ac_count: firstAc + display_seq,
    wa_count: 1,
    tle_count: 1,
    mle_count: 1,
    re_count: 1,
    ce_count: 1,
  }));
}

async function mountContest(path: string) {
  fetchResponse.mockImplementation(async (request) => {
    const pathname = new URL(request.url, 'http://localhost').pathname;
    const match = pathname.match(/^\/api\/contests\/(\d+)(.*)$/);
    const id = Number(match?.[1]);
    if (match?.[2] === '') return response(overview(id));
    if (match?.[2] === '/problems') return response(lineup(id));
    if (match?.[2] === '/problems/statistics') return statistics(id);
    if (match?.[2] === '/problems/1') {
      const item = lineup(id)[1];
      if (!item) throw new Error('Missing contest problem fixture');
      return response({
        ...item,
        creator_username: ' setter ',
        creator_nickname: ' ',
        judge_mode: 'interactive',
        examples: [],
        languages: [],
      } satisfies ContestProblem);
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });
  const meta = { requiresAuth: true, guestOnly: false, authLayout: false, portalLayout: false };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      {
        path: '/contests/:contestId',
        name: 'Contest',
        component: HomeworkDetail,
        meta: { ...meta, pageId: 'Contest' },
      },
      {
        path: '/contests/:contestId/problems',
        name: 'ContestProblems',
        component: HomeworkDetail,
        meta: { ...meta, pageId: 'ContestProblems' },
      },
      {
        path: '/contests/:contestId/problems/:seq',
        name: 'ContestProblem',
        component: ContestProblemPage,
        meta: { ...meta, pageId: 'ContestProblem' },
      },
      ...(
        ['ContestRank', 'ContestSubmissions', 'ContestAnnouncements', 'Clarifications'] as const
      ).map((name) => ({
        path: `/contests/:contestId/${name}`,
        name,
        component: HomeworkDetail,
        meta: { ...meta, pageId: name },
      })),
    ],
  });
  await router.push(path);
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp({ render: () => h(RouterView) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, createAuthSession(authApi));
  const toast = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);
  return { page, router, toast };
}

function card(page: HTMLElement) {
  return page.querySelector('section[aria-label="提交统计"]');
}

function acPercent(page: HTMLElement) {
  return card(page)?.querySelector('[aria-label="AC 占比"]')?.getAttribute('aria-valuetext');
}

it('shows contest-specific metadata and uses only the matching contest statistics row', async () => {
  statistics.mockResolvedValueOnce(response(counts(1, 2)));
  const { page } = await mountContest('/contests/1/problems/1');
  await vi.waitFor(() => expect(acPercent(page)).toBe('30.00%'));
  expect(page.querySelector('dl dd')?.textContent?.trim()).toBe('setter');
  expect(
    [...page.querySelectorAll('h1 + div .p-tag')].slice(-2).map((tag) => tag.textContent?.trim()),
  ).toEqual(['判题模式: 交互', '类型: ACM']);
  expect(page.textContent).not.toContain('栈限制');
  expect(card(page)?.textContent).not.toContain('比赛 1 题目 1');
  expect(statistics.mock.calls).toEqual([[1]]);
});

it('shows the first lineup problem below contest info, switches on hover and click, and polls only on the problems tab', async () => {
  vi.useFakeTimers();
  statistics
    .mockResolvedValueOnce(response(counts(1, 2)))
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValueOnce(response(counts(1, 4)));
  const { page, router, toast } = await mountContest('/contests/1');
  await vi.waitFor(() => expect(page.textContent).toContain('总题目数'));
  expect(card(page)).toBeNull();
  expect(statistics).not.toHaveBeenCalled();

  await router.push('/contests/1/problems');
  await vi.waitFor(() => expect(acPercent(page)).toBe('20.00%'));
  expect(card(page)?.previousElementSibling?.textContent).toContain('比赛编号');
  expect(card(page)?.querySelectorAll('[role="progressbar"]')).toHaveLength(6);
  expect(card(page)?.querySelector('h2')?.textContent).toBe('A. 比赛 1 题目 0');
  const rows = page.querySelectorAll('tbody tr');
  rows[1]?.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
  await nextTick();
  expect(card(page)?.querySelector('h2')?.textContent).toBe('B. 比赛 1 题目 1');
  expect(acPercent(page)).toBe('30.00%');
  rows[0]?.querySelector('td')?.click();
  await nextTick();
  expect(card(page)?.querySelector('h2')?.textContent).toBe('A. 比赛 1 题目 0');
  await vi.advanceTimersByTimeAsync(30_000);
  expect(statistics).toHaveBeenCalledTimes(2);
  expect(acPercent(page)).toBe('20.00%');
  expect(toast).not.toHaveBeenCalled();

  await router.push('/contests/1');
  await vi.advanceTimersByTimeAsync(60_000);
  expect(statistics).toHaveBeenCalledTimes(2);
  expect(card(page)).toBeNull();
  await router.push('/contests/1/problems');
  await vi.waitFor(() => expect(acPercent(page)).toBe('40.00%'));
  expect(statistics).toHaveBeenCalledTimes(3);
  unmount();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(statistics).toHaveBeenCalledTimes(3);
  expect(vi.getTimerCount()).toBe(0);
});

it('resets selection on contest switch and drops the previous contest response for the same problem ID', async () => {
  vi.useFakeTimers();
  let releaseOld: (value: Response) => void = () => {};
  const old = new Promise<Response>((resolve) => {
    releaseOld = resolve;
  });
  statistics
    .mockResolvedValueOnce(response(counts(1, 1)))
    .mockReturnValueOnce(old)
    .mockResolvedValue(response(counts(2, 4)));
  const { page, router } = await mountContest('/contests/1/problems');
  await vi.waitFor(() => expect(acPercent(page)).toBe('10.00%'));
  page
    .querySelectorAll('tbody tr')[1]
    ?.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
  await vi.advanceTimersByTimeAsync(30_000);
  expect(card(page)?.querySelector('h2')?.textContent).toBe('B. 比赛 1 题目 1');
  expect(statistics.mock.calls).toEqual([[1], [1]]);

  await router.push('/contests/2/problems');
  await vi.waitFor(() => expect(acPercent(page)).toBe('40.00%'));
  expect(card(page)?.querySelector('h2')?.textContent).toBe('A. 比赛 2 题目 0');
  releaseOld(response(counts(1, 5)));
  await vi.advanceTimersByTimeAsync(30_000);
  expect(acPercent(page)).toBe('40.00%');
  expect(statistics.mock.calls).toEqual([[1], [1], [2], [2]]);
});
