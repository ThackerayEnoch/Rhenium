import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, ref, type App, type VNode } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import type { components } from '@/api/generated/schema';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { Contest } from '@/features/contests/api';
import ContestScheduleBanner from './ContestScheduleBanner.vue';
import HomeworkDetail from './homeworkDetail.vue';
import ProblemsComponent from './ProblemsComponent.vue';
import RankingComponent from './RankingComponent.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

const rank: components['schemas']['ContestRankDto'] = {
  cached_at: '2026-12-20T10:00:00.000Z',
  server_time: '2026-12-20T10:00:00.000Z',
  cache_expires_at: '2026-12-20T10:00:02.500Z',
  problems: [],
  rows: [
    {
      user_id: 5,
      username: 'alice',
      nickname: 'Alice',
      problems: [],
      solved_count: 0,
      total_penalty_mins: 0,
    },
  ],
};

let app: App | undefined;
let root: HTMLElement | undefined;

function unmount() {
  app?.unmount();
  root?.remove();
  app = undefined;
}

function response(data: unknown) {
  return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
}

async function mountContest(path: string, render: () => VNode) {
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/contests/:contestId', name: 'Contest', component: placeholder },
      { path: '/contests/:contestId/rank', name: 'ContestRank', component: placeholder },
      { path: '/contests/:contestId/problems', name: 'ContestProblems', component: placeholder },
      {
        path: '/contests/:contestId/problems/:seq',
        name: 'ContestProblem',
        component: placeholder,
      },
      {
        path: '/contests/:contestId/submissions',
        name: 'ContestSubmissions',
        component: placeholder,
      },
      {
        path: '/contests/:contestId/announcements',
        name: 'ContestAnnouncements',
        component: placeholder,
      },
      {
        path: '/contests/:contestId/clarifications',
        name: 'Clarifications',
        component: placeholder,
      },
    ],
  });
  await router.push(path);
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({ render })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, createAuthSession(authApi));
  app.mount(container);
  return container;
}

function maybeRefreshButton(page: HTMLElement) {
  return Array.from(page.querySelectorAll('button')).find(
    (button) => button.textContent?.trim() === '刷新',
  );
}

function refreshButton(page: HTMLElement) {
  const button = maybeRefreshButton(page);
  if (!button) throw new Error('Refresh button is missing');
  return button;
}

function autoRefreshToggle(page: HTMLElement) {
  const toggle = page.querySelector<HTMLInputElement>('#contest-rank-auto-refresh');
  if (!toggle) throw new Error('Auto-refresh toggle is missing');
  return toggle;
}

function showUsernameToggle(page: HTMLElement) {
  const toggle = page.querySelector<HTMLInputElement>('#contest-rank-show-username');
  if (!toggle) throw new Error('Show-username toggle is missing');
  return toggle;
}

afterEach(() => {
  unmount();
  vi.useRealTimers();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

it('hides the username column by default and reveals it when toggled on', async () => {
  fetchResponse.mockImplementation(async () => response(rank));
  const page = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: 1, canManage: false }),
  );
  await vi.waitFor(() => expect(page.querySelector('tbody tr')).not.toBeNull());
  expect(showUsernameToggle(page).checked).toBe(false);
  expect(Array.from(page.querySelectorAll('thead th')).map((cell) => cell.textContent)).toEqual([
    '排名',
    '姓名',
    '总时间',
    'AC',
  ]);
  expect(
    Array.from(page.querySelectorAll('tbody td'))
      .slice(0, 2)
      .map((cell) => cell.textContent),
  ).toEqual(['1', 'Alice']);

  showUsernameToggle(page).click();
  await vi.waitFor(() => {
    expect(Array.from(page.querySelectorAll('thead th')).map((cell) => cell.textContent)).toEqual([
      '排名',
      '用户名',
      '姓名',
      '总时间',
      'AC',
    ]);
  });
  expect(
    Array.from(page.querySelectorAll('tbody td'))
      .slice(0, 3)
      .map((cell) => cell.textContent),
  ).toEqual(['1', 'alice', 'Alice']);
});

it('enables auto-refresh by default hiding manual refresh, and gates manual refresh when turned off', async () => {
  vi.useFakeTimers({ now: new Date('2000-01-01T00:00:00Z') });
  fetchResponse.mockImplementation(async () => response(rank));
  const page = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: 1, canManage: false }),
  );
  await vi.waitFor(() => expect(page.querySelector('tbody tr')).not.toBeNull());
  expect(page.textContent).toContain('数据更新倒计时: 3秒');
  expect(autoRefreshToggle(page).checked).toBe(true);
  expect(maybeRefreshButton(page)).toBeUndefined();

  // Turning auto-refresh off reveals manual refresh button gated by countdown
  autoRefreshToggle(page).click();
  await nextTick();
  expect(autoRefreshToggle(page).checked).toBe(false);
  expect(refreshButton(page).disabled).toBe(true);
  refreshButton(page).click();
  expect(fetchResponse).toHaveBeenCalledTimes(1);

  await vi.advanceTimersByTimeAsync(1000);
  expect(page.textContent).toContain('数据更新倒计时: 2秒');
  await vi.advanceTimersByTimeAsync(1000);
  expect(page.textContent).toContain('数据更新倒计时: 1秒');
  expect(refreshButton(page).disabled).toBe(true);
  await vi.advanceTimersByTimeAsync(500);
  expect(page.textContent).toContain('可获取最新数据');
  expect(refreshButton(page).disabled).toBe(false);

  refreshButton(page).click();
  expect(fetchResponse).toHaveBeenCalledTimes(2);
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 3秒'));
  expect(refreshButton(page).disabled).toBe(true);
});

it.each([
  { cache_expires_at: undefined },
  { cache_expires_at: 'invalid' },
  { server_time: undefined },
  { server_time: 'invalid' },
  { cache_expires_at: '2026-12-20T09:59:59.000Z' },
])(
  'allows refresh immediately without auto-refresh loops for expired or unusable metadata %j',
  async (metadata) => {
    vi.useFakeTimers();
    fetchResponse.mockImplementation(async () => response({ ...rank, ...metadata }));
    const page = await mountContest('/contests/1/rank', () =>
      h(RankingComponent, { contestId: 1, canManage: false }),
    );
    await vi.waitFor(() => expect(page.textContent).toContain('可获取最新数据'));
    expect(page.textContent).not.toMatch(/NaN|数据更新倒计时/);
    expect(vi.getTimerCount()).toBe(0);
    expect(autoRefreshToggle(page).checked).toBe(true);
    expect(maybeRefreshButton(page)).toBeUndefined();
    await vi.advanceTimersByTimeAsync(5000);
    expect(fetchResponse).toHaveBeenCalledTimes(1);

    autoRefreshToggle(page).click();
    await nextTick();
    expect(refreshButton(page).disabled).toBe(false);
    refreshButton(page).click();
    expect(fetchResponse).toHaveBeenCalledTimes(2);
    await vi.waitFor(() => expect(refreshButton(page).disabled).toBe(false));
  },
);

it('clears the old countdown on contest switch and ignores a superseded rank response', async () => {
  vi.useFakeTimers();
  let releaseOldResponse: (value: Response) => void = () => {};
  const oldResponse = new Promise<Response>((resolve) => {
    releaseOldResponse = resolve;
  });
  fetchResponse
    .mockResolvedValueOnce(response(rank))
    .mockReturnValueOnce(oldResponse)
    .mockResolvedValueOnce(
      response({
        ...rank,
        cache_expires_at: '2026-12-20T10:00:05.000Z',
        rows: rank.rows.map((row) => ({ ...row, nickname: 'Carol' })),
      }),
    );
  const contestId = ref(1);
  const page = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: contestId.value, canManage: false }),
  );
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 3秒'));
  expect(vi.getTimerCount()).toBe(1);

  contestId.value = 2;
  await nextTick();
  expect(fetchResponse.mock.calls[1]?.[0].url).toContain('/api/contests/2/rank');
  expect(page.textContent).toContain('加载排行榜中');
  expect(vi.getTimerCount()).toBe(0);

  contestId.value = 3;
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 5秒'));
  expect(fetchResponse.mock.calls[2]?.[0].url).toContain('/api/contests/3/rank');
  releaseOldResponse(response(rank));
  await vi.advanceTimersByTimeAsync(2500);
  expect(page.textContent).toContain('Carol');
  expect(page.textContent).toContain('数据更新倒计时: 3秒');
  expect(maybeRefreshButton(page)).toBeUndefined();
});

it('removes the active rank countdown timer when the page unmounts', async () => {
  vi.useFakeTimers();
  fetchResponse.mockResolvedValueOnce(response(rank));
  const page = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: 1, canManage: false }),
  );
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 3秒'));
  expect(vi.getTimerCount()).toBe(1);
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

it('auto-reloads once on positive countdown expiry by default and keeps contest switches isolated', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-20T10:00:00.000Z') });
  fetchResponse.mockImplementation(async () => response(rank));
  const contestId = ref(1);
  const page = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: contestId.value, canManage: false }),
  );
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 3秒'));
  expect(autoRefreshToggle(page).checked).toBe(true);
  expect(maybeRefreshButton(page)).toBeUndefined();

  // Positive countdown hits 0 -> triggers exactly 1 automatic reload
  await vi.advanceTimersByTimeAsync(2500);
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(2));

  // Turn off auto-refresh, then switch contest -> resets back to default ON without firing stale timers
  autoRefreshToggle(page).click();
  await nextTick();
  expect(maybeRefreshButton(page)).toBeDefined();

  contestId.value = 2;
  await nextTick();
  await vi.waitFor(() => {
    expect(fetchResponse).toHaveBeenCalledTimes(3);
    expect(page.querySelector<HTMLInputElement>('#contest-rank-auto-refresh')).not.toBeNull();
  });
  expect(autoRefreshToggle(page).checked).toBe(true);
  expect(maybeRefreshButton(page)).toBeUndefined();

  // Zero-cooldown response with default-on auto-refresh MUST NOT trigger an infinite reload loop
  unmount();
  fetchResponse.mockReset();
  fetchResponse.mockImplementation(async () =>
    response({ ...rank, cache_expires_at: rank.server_time }),
  );
  const zeroPage = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: 1, canManage: false }),
  );
  await vi.waitFor(() => expect(zeroPage.textContent).toContain('可获取最新数据'));
  expect(autoRefreshToggle(zeroPage).checked).toBe(true);
  await vi.advanceTimersByTimeAsync(5000);
  expect(fetchResponse).toHaveBeenCalledTimes(1);
});

it('resumes auto-refresh once when re-enabled after a positive countdown expired, without premature or zero-cooldown loops', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-20T10:00:00.000Z') });
  fetchResponse.mockImplementation(async () => response(rank));
  const contestId = ref(1);
  const page = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: contestId.value, canManage: false }),
  );
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 3秒'));
  expect(fetchResponse).toHaveBeenCalledTimes(1);

  // Turning off and back on BEFORE expiry does NOT trigger a premature request
  autoRefreshToggle(page).click();
  await nextTick();
  autoRefreshToggle(page).click();
  await nextTick();
  expect(fetchResponse).toHaveBeenCalledTimes(1);

  // Turn off before expiry and let positive countdown reach 0 -> zero extra requests
  autoRefreshToggle(page).click();
  await nextTick();
  await vi.advanceTimersByTimeAsync(2500);
  expect(page.textContent).toContain('可获取最新数据');
  expect(refreshButton(page).disabled).toBe(false);
  expect(fetchResponse).toHaveBeenCalledTimes(1);

  // Re-enabling auto-refresh after positive cooldown expired hides manual button and fires exactly one reload
  autoRefreshToggle(page).click();
  await nextTick();
  expect(maybeRefreshButton(page)).toBeUndefined();
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(2));
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 3秒'));

  // Second positive response expires -> auto-refresh continues reloading automatically
  await vi.advanceTimersByTimeAsync(2500);
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(3));

  // Contest switch while expired in manual mode resets cleanly without firing old contest reload
  autoRefreshToggle(page).click();
  await nextTick();
  await vi.advanceTimersByTimeAsync(2500);
  expect(fetchResponse).toHaveBeenCalledTimes(3);
  contestId.value = 2;
  await nextTick();
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(4));
  expect(fetchResponse.mock.calls[3]?.[0].url).toContain('/api/contests/2/rank');

  // Zero-cooldown or invalid timestamps never fire when toggling auto-refresh off and back on
  unmount();
  fetchResponse.mockReset();
  fetchResponse.mockImplementation(async () =>
    response({ ...rank, cache_expires_at: rank.server_time }),
  );
  const zeroPage = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: 1, canManage: false }),
  );
  await vi.waitFor(() => expect(zeroPage.textContent).toContain('可获取最新数据'));
  autoRefreshToggle(zeroPage).click();
  await nextTick();
  autoRefreshToggle(zeroPage).click();
  await nextTick();
  await vi.advanceTimersByTimeAsync(5000);
  expect(fetchResponse).toHaveBeenCalledTimes(1);
});

it('shows all six verdict colors and leaves unavailable attempt statuses blank', async () => {
  const statuses = ['AC', 'WA', 'TLE', 'MLE', 'RE', 'CE', null, undefined] as const;
  const lineup: components['schemas']['ContestProblemDto'][] = statuses.map((status, index) => ({
    problem_id: index + 10,
    display_seq: index,
    title: `比赛题目 ${index}`,
    time_limit_ms: 1000,
    memory_limit_mb: 128,
    stack_limit_mb: 64,
    submission_count: 10,
    ac_count: 1,
    progress: status === 'AC' ? 'accepted' : 'attempted',
    user_status: status,
  }));
  fetchResponse.mockResolvedValueOnce(response(lineup));
  const page = await mountContest('/contests/1/problems', () =>
    h(ProblemsComponent, { contestId: 1 }),
  );
  await vi.waitFor(() => expect(page.querySelectorAll('tbody tr')).toHaveLength(statuses.length));
  const tags = Array.from(page.querySelectorAll('tbody td:first-child')).map((cell) =>
    cell.querySelector<HTMLElement>('.p-tag'),
  );
  expect(tags.map((tag) => tag?.textContent)).toEqual([
    'AC',
    'WA',
    'TLE',
    'MLE',
    'RE',
    'CE',
    undefined,
    undefined,
  ]);
  expect(tags[0]?.classList.contains('p-tag-success')).toBe(true);
  expect(tags[1]?.classList.contains('p-tag-danger')).toBe(true);
  expect(tags.slice(2, 6).map((tag) => tag?.style.backgroundColor)).toEqual([
    '#000',
    '#000',
    '#9c3dcd',
    '#facc15',
  ]);
});

it('shows the formatted last update of the contest in the overview', async () => {
  const contest: Contest = {
    id: 1,
    title: '测试比赛',
    creator_id: 5,
    creator_username: 'alice',
    creator_nickname: 'Alice',
    access_mode: 'public',
    phase: 'ended',
    start_time: '2026-12-19T08:00:00Z',
    end_time: '2026-12-19T10:00:00Z',
    server_time: '2026-12-21T12:00:00Z',
    updated_at: new Date(2026, 11, 20, 12, 34, 56).toISOString(),
    can_edit_core: false,
    can_manage: false,
    can_join: false,
    is_registered: true,
    is_visible: true,
    has_password: false,
    participant_count: 1,
    problem_count: 1,
    solved_count: 1,
    code_share: false,
    open_case_result: false,
    languages: [],
  };
  fetchResponse.mockResolvedValueOnce(response(contest));
  const page = await mountContest('/contests/1', () => h(HomeworkDetail));
  await vi.waitFor(() => expect(page.textContent).toContain('最近更新'));
  const label = Array.from(page.querySelectorAll('span')).find(
    (element) => element.textContent === '最近更新',
  );
  expect(label?.nextElementSibling?.textContent).toBe('2026-12-20 12:34:56');
});

it('stops the contest banner clock immediately for ended contests and emits phaseBoundary once when a running contest ends', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-19T09:59:58Z') });
  const endedContest: Contest = {
    id: 1,
    title: '已结束比赛',
    creator_id: 5,
    creator_username: 'alice',
    creator_nickname: 'Alice',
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
    problem_count: 1,
    solved_count: 1,
    code_share: false,
    open_case_result: false,
    languages: [],
  };

  const endedPage = await mountContest('/contests/1/rank', () =>
    h(ContestScheduleBanner, { contest: endedContest, phase: 'ended' }),
  );
  expect(endedPage.textContent).toContain('已结束比赛');
  expect(vi.getTimerCount()).toBe(0);
  unmount();

  const onPhaseBoundary = vi.fn();
  const runningContest: Contest = {
    ...endedContest,
    title: '即将结束比赛',
    phase: 'running',
    server_time: '2026-12-19T09:59:58Z',
  };
  const runningPage = await mountContest('/contests/1/rank', () =>
    h(ContestScheduleBanner, {
      contest: runningContest,
      phase: 'running',
      onPhaseBoundary,
    }),
  );
  expect(runningPage.textContent).toContain('即将结束比赛');
  expect(vi.getTimerCount()).toBe(1);

  await vi.advanceTimersByTimeAsync(2000);
  await nextTick();
  expect(onPhaseBoundary).toHaveBeenCalledTimes(1);
  expect(vi.getTimerCount()).toBe(0);
});

it('tracks changing cooldown windows on consecutive same-contest refreshes without reading stale timestamps while reusing table rows', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-20T10:00:00.000Z') });
  const makeSameRowsRank = (
    serverTime: string,
    cacheExpiresAt: string,
    cachedAt: string,
  ): components['schemas']['ContestRankDto'] => ({
    cached_at: cachedAt,
    server_time: serverTime,
    cache_expires_at: cacheExpiresAt,
    problems: [{ display_seq: 0, problem_id: 1, title: 'A+B' }],
    rows: [
      {
        user_id: 5,
        username: 'alice',
        nickname: 'Alice',
        problems: [{ is_solved: true, is_first_blood: true, wrong_tries: 0, solved_time_mins: 10 }],
        solved_count: 1,
        total_penalty_mins: 10,
      },
    ],
  });

  fetchResponse
    // 1) Initial 2s cooldown
    .mockResolvedValueOnce(
      response(
        makeSameRowsRank(
          '2026-12-20T10:00:00.000Z',
          '2026-12-20T10:00:02.000Z',
          '2026-12-20T10:00:00.000Z',
        ),
      ),
    )
    // 2) Auto-refresh receives 5s cooldown with identical scoreboard rows
    .mockResolvedValueOnce(
      response(
        makeSameRowsRank(
          '2026-12-20T10:00:02.000Z',
          '2026-12-20T10:00:07.000Z',
          '2026-12-20T10:00:02.000Z',
        ),
      ),
    )
    // 3) Auto-refresh receives 0s cooldown (expired)
    .mockResolvedValueOnce(
      response(
        makeSameRowsRank(
          '2026-12-20T10:00:07.000Z',
          '2026-12-20T10:00:07.000Z',
          '2026-12-20T10:00:07.000Z',
        ),
      ),
    )
    // 4) Manual refresh recovers 3s positive cooldown
    .mockResolvedValueOnce(
      response(
        makeSameRowsRank(
          '2026-12-20T10:00:12.000Z',
          '2026-12-20T10:00:15.000Z',
          '2026-12-20T10:00:12.000Z',
        ),
      ),
    )
    // 5) Re-enabled auto-refresh fires on 3s expiry and receives invalid timestamp
    .mockResolvedValueOnce(
      response(makeSameRowsRank('2026-12-20T10:00:15.000Z', 'invalid', '2026-12-20T10:00:15.000Z')),
    );

  const page = await mountContest('/contests/1/rank', () =>
    h(RankingComponent, { contestId: 1, canManage: false }),
  );
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 2秒'));
  const initialRowEl = page.querySelector('tbody tr');
  expect(initialRowEl).not.toBeNull();
  expect(fetchResponse).toHaveBeenCalledTimes(1);

  // 2s expires -> receives 5s cooldown; must show 5秒 (not stale 2秒) and preserve table DOM node
  await vi.advanceTimersByTimeAsync(2000);
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 5秒'));
  expect(fetchResponse).toHaveBeenCalledTimes(2);
  expect(page.querySelector('tbody tr')).toBe(initialRowEl);
  expect(page.querySelector('[title="缓存时间：2026-12-20T10:00:02.000Z"]')).not.toBeNull();

  // Advancing 2s into the 5s window MUST NOT fire early
  await vi.advanceTimersByTimeAsync(2000);
  expect(fetchResponse).toHaveBeenCalledTimes(2);
  expect(page.textContent).toContain('数据更新倒计时: 3秒');

  // Remaining 3s expires -> fires exactly once and receives 0s cooldown (0 timers, no loop)
  await vi.advanceTimersByTimeAsync(3000);
  await vi.waitFor(() => expect(page.textContent).toContain('可获取最新数据'));
  expect(fetchResponse).toHaveBeenCalledTimes(3);
  expect(vi.getTimerCount()).toBe(0);
  expect(page.querySelector('tbody tr')).toBe(initialRowEl);
  await vi.advanceTimersByTimeAsync(5000);
  expect(fetchResponse).toHaveBeenCalledTimes(3);

  // Turn off auto-refresh, manually refresh to recover a 3s positive cooldown
  autoRefreshToggle(page).click();
  await nextTick();
  expect(refreshButton(page).disabled).toBe(false);
  refreshButton(page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('数据更新倒计时: 3秒'));
  expect(fetchResponse).toHaveBeenCalledTimes(4);
  expect(refreshButton(page).disabled).toBe(true);
  expect(page.querySelector('tbody tr')).toBe(initialRowEl);

  // Re-enable auto-refresh -> hides manual button and continues auto-refresh on expiry
  autoRefreshToggle(page).click();
  await nextTick();
  expect(maybeRefreshButton(page)).toBeUndefined();
  expect(fetchResponse).toHaveBeenCalledTimes(4);

  await vi.advanceTimersByTimeAsync(3000);
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(5));
  await vi.waitFor(() => expect(page.textContent).toContain('可获取最新数据'));
  expect(vi.getTimerCount()).toBe(0);
  expect(page.querySelector('tbody tr')).toBe(initialRowEl);
});
