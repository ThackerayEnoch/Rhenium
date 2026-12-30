import ToastService from 'primevue/toastservice';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, ref, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { utils, writeFileXLSX, type WorkBook } from 'xlsx';
import type { components } from '@/api/generated/schema';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import RankingComponent from './RankingComponent.vue';
import RankingTable from './RankingTable.vue';
import type { PreparedRankProblem, PreparedRankRow } from './rankingModel';
import { buildRankExport } from './rankExport';

vi.mock('xlsx', async (importOriginal) => ({
  ...(await importOriginal<typeof import('xlsx')>()),
  writeFileXLSX: vi.fn(),
}));

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

type Rank = components['schemas']['ContestRankDto'];
const noAttempt = { is_solved: false, is_first_blood: false, wrong_tries: 0 };
const rank: Rank = {
  cached_at: '2026-01-03T12:00:00Z',
  server_time: '2026-01-03T12:00:00Z',
  cache_expires_at: '2026-01-03T12:00:00Z',
  problems: [
    { display_seq: 0, problem_id: 1, title: 'First' },
    { display_seq: 26, problem_id: 2, title: 'Last' },
  ],
  rows: Array.from({ length: 22 }, (_, index) => {
    const solved = index < 20;
    return {
      user_id: index + 10,
      username: `user-${index + 1}`,
      nickname: `姓名 ${index + 1}`,
      problems: [
        {
          ...noAttempt,
          is_solved: solved,
          wrong_tries: index === 1 || index === 20 ? 2 : 0,
          solved_time_mins: solved ? 15 : null,
        },
        noAttempt,
      ],
      solved_count: Number(solved),
      total_penalty_mins: solved ? (index === 1 ? 55 : 15) : 0,
    };
  }),
};

const labels = ['导出已做名单', '导出未做名单', '导出全部名单'];
const headers = ['排名', '用户名', '姓名', '解题数', '总罚时', 'A', 'AA'];
let app: App | undefined;
let root: HTMLElement | undefined;

async function mountRanking(
  canManage: boolean,
  data = rank,
  options?: {
    selfUser?: { id: number; username: string; nickname: string };
    viewportDesktop?: boolean;
    failStatus?: number;
  },
) {
  if (options?.viewportDesktop !== undefined) {
    vi.stubGlobal(
      'matchMedia',
      vi.fn().mockImplementation((query: string) => ({
        matches: options.viewportDesktop,
        media: query,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      })),
    );
  }
  if (options?.failStatus) {
    fetchResponse.mockResolvedValue(
      Response.json(
        { code: 'INTERNAL_ERROR', message: '服务暂不可用', trace_id: 'test', data: null },
        { status: options.failStatus },
      ),
    );
  } else {
    fetchResponse.mockResolvedValue(
      Response.json({ code: 'OK', message: 'success', trace_id: 'test', data }),
    );
  }
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/contests/:contestId/rank', name: 'ContestRank', component: placeholder },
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
      { path: '/submissions/:submissionId', name: 'Submission', component: placeholder },
    ],
  });
  await router.push('/contests/1/rank');
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  const props = { contestId: 1, canManage, contestTitle: '课程/期末:*' };
  const session = createAuthSession(authApi);
  if (options?.selfUser) {
    session.state.status = 'authenticated';
    session.state.user = {
      ...options.selfUser,
      password_initialized: true,
      roles: [],
      perms: canManage ? ['contest:update'] : [],
    };
  } else if (canManage) {
    session.state.status = 'authenticated';
    session.state.user = {
      id: 9,
      username: 'hidden-admin',
      nickname: 'Hidden Admin',
      password_initialized: true,
      roles: [],
      perms: ['contest:update'],
    };
  }
  app = createApp(RankingComponent, props)
    .use(router)
    .use(ToastService)
    .use(PrimeVue)
    .provide(authSessionKey, session);
  app.mount(container);
  if (options?.failStatus) {
    await vi.waitFor(() => expect(container.textContent).toContain('排行榜加载失败'));
  } else if (data.rows.length > 0) {
    await vi.waitFor(() => expect(container.querySelector('tbody tr')).not.toBeNull());
  } else {
    await vi.waitFor(() => expect(container.textContent).toContain('暂无排行数据'));
  }
  return container;
}

function findButton(page: HTMLElement, label: string) {
  return Array.from(page.querySelectorAll('button')).find(
    (button) => button.textContent?.trim() === label,
  );
}

function worksheetRows(workbook: WorkBook) {
  const sheet = workbook.Sheets[workbook.SheetNames[0] ?? ''];
  if (!sheet) throw new Error('Missing worksheet');
  return utils.sheet_to_json<(string | number)[]>(sheet, { header: 1 });
}

async function exportRows(page: HTMLElement, label: string) {
  vi.mocked(writeFileXLSX).mockClear();
  const button = findButton(page, label);
  expect(button).toBeDefined();
  button?.click();
  await vi.waitFor(() => expect(writeFileXLSX).toHaveBeenCalledTimes(1));
  const call = vi.mocked(writeFileXLSX).mock.calls[0];
  if (!call) throw new Error('Missing workbook');
  const [book, name] = call;
  expect(name).toMatch(/^排行榜_课程_期末_+_[^/\\:*?"<>|]+\.xlsx$/u);
  return worksheetRows(book);
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
  vi.mocked(writeFileXLSX).mockClear();
  vi.unstubAllGlobals();
  vi.stubGlobal('fetch', fetchResponse);
});

it('omits all Excel export controls for non-managers', async () => {
  const page = await mountRanking(false);
  for (const label of labels) expect(findButton(page, label)).toBeUndefined();
});

it('exports the full scoreboard across pages, keeping ranks and omitting hidden users', async () => {
  const page = await mountRanking(true);
  expect(page.querySelectorAll('tbody tr')).toHaveLength(20);
  expect(page.textContent).not.toContain('user-21');
  const solved = await exportRows(page, '导出已做名单');
  expect(solved).toHaveLength(21);
  expect(solved.slice(0, 3)).toEqual([
    headers,
    [1, 'user-1', '姓名 1', 1, 15, '15', ''],
    [2, 'user-2', '姓名 2', 1, 55, '15(-2)', ''],
  ]);
  const unsolved = await exportRows(page, '导出未做名单');
  expect(unsolved).toEqual([
    headers,
    [21, 'user-21', '姓名 21', 0, 0, '(-2)', ''],
    [22, 'user-22', '姓名 22', 0, 0, '', ''],
  ]);
  const all = await exportRows(page, '导出全部名单');
  expect(all).toEqual([...solved, ...unsolved.slice(1)]);
  expect(all.flat()).not.toContain('hidden-admin');
  expect(fetchResponse).toHaveBeenCalledTimes(1);
});

it('exports a header-only workbook when the filter has no matches', async () => {
  const page = await mountRanking(true, { ...rank, rows: rank.rows.slice(20) });
  expect(await exportRows(page, '导出已做名单')).toEqual([headers]);
});

it('keeps exported filename components within common filesystem limits', () => {
  const longTitle = buildRankExport(rank, '😀'.repeat(100), 'all').filename;
  expect(new TextEncoder().encode(longTitle).byteLength).toBeLessThanOrEqual(255);
  const reservedTitle = buildRankExport(rank, 'CON.final', 'all').filename;
  expect(reservedTitle).not.toMatch(/^con\./i);
  expect(reservedTitle).toContain('CON.final_全部名单.xlsx');
});

it('applies scored-attempt counts and filters for zero/CE-only/WA/AC participants while preserving ranks, headers, and full exports', async () => {
  const fourPersonRank: Rank = {
    cached_at: '2026-01-03T12:00:00Z',
    server_time: '2026-01-03T12:00:00Z',
    cache_expires_at: '2026-01-03T12:00:00Z',
    problems: [{ display_seq: 0, problem_id: 101, title: '两数之和' }],
    rows: [
      {
        user_id: 1,
        username: 'ac_user',
        nickname: '一次AC',
        solved_count: 1,
        total_penalty_mins: 15,
        last_ac_at: '2026-01-03T11:15:00Z',
        problems: [{ is_solved: true, is_first_blood: true, wrong_tries: 0, solved_time_mins: 15 }],
      },
      {
        user_id: 2,
        username: 'wa_user',
        nickname: '两次WA',
        solved_count: 0,
        total_penalty_mins: 0,
        problems: [{ is_solved: false, is_first_blood: false, wrong_tries: 2 }],
      },
      {
        user_id: 3,
        username: 'ce_only_user',
        nickname: '仅CE无计分',
        solved_count: 0,
        total_penalty_mins: 0,
        problems: [{ ...noAttempt }],
      },
      {
        user_id: 4,
        username: 'zero_user',
        nickname: '零提交',
        solved_count: 0,
        total_penalty_mins: 0,
        problems: [{ ...noAttempt }],
      },
    ],
  };

  const page = await mountRanking(true, fourPersonRank, {
    selfUser: { id: 4, username: 'zero_user', nickname: '零提交' },
  });

  // Problem header links to ContestProblem and shows 1 / 2 (AC / scored attempts excluding CE-only & zero)
  const problemLink = page.querySelector<HTMLAnchorElement>(
    'thead a[href="/contests/1/problems/0"]',
  );
  expect(problemLink).not.toBeNull();
  expect(problemLink?.textContent).toContain('A');
  expect(problemLink?.textContent).toContain('1 / 2');
  expect(problemLink?.getAttribute('title')).toContain('两数之和');
  expect(problemLink?.getAttribute('title')).toContain('AC 1 / 计分尝试 2 人');

  // Filter to scored attempts -> exactly 2 rows (ac_user + wa_user), original ranks 1 & 2 preserved
  const scoredButton = findButton(page, '仅看有计分记录 (2)');
  expect(scoredButton).toBeDefined();
  scoredButton?.click();
  await vi.waitFor(() => expect(page.querySelectorAll('tbody tr')).toHaveLength(2));
  expect(page.textContent).toContain('一次AC');
  expect(page.textContent).toContain('两次WA');
  expect(page.textContent).not.toContain('仅CE无计分');
  expect(page.textContent).not.toContain('零提交');
  // Header stats remain full-scoreboard 1 / 2
  expect(page.querySelector('thead a[href="/contests/1/problems/0"]')?.textContent).toContain(
    '1 / 2',
  );

  // Full export while filtered still exports all 4 participants (including username column)
  const exportedAll = await exportRows(page, '导出全部名单');
  expect(exportedAll).toHaveLength(5);

  // Search by username still works even when username column is hidden, preserving original rank #2
  const searchInput = page.querySelector<HTMLInputElement>('input[aria-label="搜索用户名或姓名"]');
  expect(searchInput).not.toBeNull();
  if (searchInput) {
    searchInput.value = 'wa_user';
    searchInput.dispatchEvent(new Event('input'));
  }
  await vi.waitFor(() => expect(page.querySelectorAll('tbody tr')).toHaveLength(1));
  expect(page.querySelector('tbody td')?.textContent).toBe('2');

  // Locate me clears filter & search so filtered-out current user (#4) becomes visible and highlighted
  const locateBtn = findButton(page, '定位到我');
  expect(locateBtn).toBeDefined();
  locateBtn?.click();
  await vi.waitFor(() => expect(page.querySelectorAll('tbody tr')).toHaveLength(4));
  const selfTr = page.querySelector('tbody tr.self-user-row.current-user-row');
  expect(selfTr?.textContent).toContain('零提交');
});

it('freezes the visible summary columns on desktop (4 default, 5 with username shown) and unfreezes on narrow viewports', async () => {
  const wideRank: Rank = {
    ...rank,
    problems: Array.from({ length: 10 }, (_, index) => ({
      display_seq: index,
      problem_id: 100 + index,
      title: `竞赛题目 ${index + 1}`,
    })),
    rows: [
      {
        user_id: 10,
        username: 'long_nick_user',
        nickname: '计算机学院算法竞赛集训队超长昵称展示验证同学',
        solved_count: 1,
        total_penalty_mins: 12,
        problems: Array.from({ length: 10 }, (_, idx) =>
          idx === 0
            ? { is_solved: true, is_first_blood: true, wrong_tries: 0, solved_time_mins: 12 }
            : noAttempt,
        ),
      },
    ],
  };

  // Desktop (>= 768px): 4 frozen header columns by default, 5 when show-username toggled on
  const desktopPage = await mountRanking(false, wideRank, { viewportDesktop: true });
  const initialFrozen = Array.from(
    desktopPage.querySelectorAll<HTMLElement>('thead th.rank-frozen-col'),
  );
  expect(initialFrozen).toHaveLength(4);
  expect(initialFrozen.map((th) => th.style.left)).toEqual(['0px', '64px', '200px', '284px']);
  desktopPage.querySelector<HTMLInputElement>('#contest-rank-show-username')?.click();
  await vi.waitFor(() =>
    expect(desktopPage.querySelectorAll('thead th.rank-frozen-col')).toHaveLength(5),
  );
  expect(
    Array.from(desktopPage.querySelectorAll<HTMLElement>('thead th.rank-frozen-col')).map(
      (th) => th.style.left,
    ),
  ).toEqual(['0px', '64px', '176px', '312px', '396px']);
  expect(desktopPage.querySelector('thead a[href="/contests/1/problems/0"]')).not.toBeNull();
  expect(desktopPage.querySelector('thead a[href="/contests/1/problems/9"]')).not.toBeNull();
  expect(desktopPage.querySelector('tbody td.rank-problem-col.rank-cell-fb')).not.toBeNull();

  app?.unmount();
  root?.remove();

  // Mobile (375px < 768px): 0 frozen header columns, first & last problem links accessible
  const mobilePage = await mountRanking(false, wideRank, { viewportDesktop: false });
  expect(mobilePage.querySelectorAll('thead th.rank-frozen-col')).toHaveLength(0);
  expect(mobilePage.querySelector('thead a[href="/contests/1/problems/0"]')).not.toBeNull();
  expect(mobilePage.querySelector('thead a[href="/contests/1/problems/9"]')).not.toBeNull();
});

it('renders structured empty, no-match filter reset, and error retry states', async () => {
  const emptyPage = await mountRanking(false, { ...rank, rows: [] });
  expect(emptyPage.textContent).toContain('暂无排行数据');

  app?.unmount();
  root?.remove();

  const normalPage = await mountRanking(false, rank);
  const searchInput = normalPage.querySelector<HTMLInputElement>(
    'input[aria-label="搜索用户名或姓名"]',
  );
  if (searchInput) {
    searchInput.value = 'no-such-person';
    searchInput.dispatchEvent(new Event('input'));
  }
  await vi.waitFor(() => expect(normalPage.textContent).toContain('没有符合筛选条件的选手'));
  findButton(normalPage, '清空筛选')?.click();
  await vi.waitFor(() => expect(normalPage.querySelectorAll('tbody tr')).toHaveLength(20));

  app?.unmount();
  root?.remove();

  const errPage = await mountRanking(false, rank, { failStatus: 500 });
  expect(errPage.textContent).toContain('排行榜加载失败');
  expect(errPage.textContent).toContain('请求失败，请稍后重试');
  const retryButton = findButton(errPage, '重试');
  expect(retryButton).toBeDefined();
  fetchResponse.mockResolvedValueOnce(
    Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: rank }),
  );
  retryButton?.click();
  await vi.waitFor(() => expect(errPage.querySelectorAll('tbody tr')).toHaveLength(20));
});

it('clears active search and status filters when locating a user on page 2, jumps to page 2, scrolls, and still resets pagination on manual filter changes', async () => {
  const twentyFiveRank: Rank = {
    ...rank,
    rows: Array.from({ length: 25 }, (_, index) => {
      const solved = index < 20;
      return {
        user_id: 100 + index + 1,
        username: `user-${index + 1}`,
        nickname: `选手 ${index + 1}`,
        problems: [
          {
            ...noAttempt,
            is_solved: solved,
            solved_time_mins: solved ? 10 + index : null,
          },
          noAttempt,
        ],
        solved_count: Number(solved),
        total_penalty_mins: solved ? 10 + index : 0,
      };
    }),
  };

  const scrollSpy = vi.fn();
  const originalScrollIntoView = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = scrollSpy;

  try {
    const page = await mountRanking(false, twentyFiveRank, {
      selfUser: { id: 125, username: 'user-25', nickname: '选手 25' },
    });

    // Initially on page 1 (20 rows; user-25 is on page 2)
    expect(page.querySelectorAll('tbody tr')).toHaveLength(20);
    expect(page.textContent).not.toContain('user-25');

    // Filter out user-25 via search + solved-only filter
    const searchInput = page.querySelector<HTMLInputElement>(
      'input[aria-label="搜索用户名或姓名"]',
    );
    if (!searchInput) throw new Error('Missing search input');
    searchInput.value = 'user-1';
    searchInput.dispatchEvent(new Event('input'));
    findButton(page, '仅看有 AC (20)')?.click();
    await vi.waitFor(() => {
      const visibleUsers = Array.from(page.querySelectorAll('tbody tr'), (tr) => tr.textContent);
      expect(visibleUsers.some((text) => text?.includes('选手 1'))).toBe(true);
      expect(visibleUsers.some((text) => text?.includes('选手 25'))).toBe(false);
    });

    // Click "定位到我" -> clears filters, jumps to page 2 (rows 21..25), highlights rank #25, and scrolls
    findButton(page, '定位到我')?.click();
    await vi.waitFor(() => {
      expect(searchInput.value).toBe('');
      expect(page.querySelectorAll('tbody tr')).toHaveLength(5);
      const selfRow = page.querySelector('tbody tr.self-user-row.current-user-row');
      expect(selfRow).not.toBeNull();
      expect(selfRow?.querySelector('td')?.textContent).toBe('25');
      expect(selfRow?.textContent).toContain('选手 25');
      expect(scrollSpy).toHaveBeenCalledTimes(1);
    });

    // Manually changing filter from page 2 still resets pagination back to page 1
    findButton(page, '仅看有 AC (20)')?.click();
    await vi.waitFor(() => {
      expect(page.querySelectorAll('tbody tr')).toHaveLength(20);
      expect(page.querySelector('tbody td')?.textContent).toBe('1');
    });
  } finally {
    Element.prototype.scrollIntoView = originalScrollIntoView;
  }
});

it('switches total penalty display between minutes and HH:MM and supports drag-to-scroll on problem columns without breaking clicks', async () => {
  const customRank: Rank = {
    ...rank,
    rows: [
      {
        user_id: 201,
        username: 'tester',
        nickname: '测试同学',
        solved_count: 2,
        total_penalty_mins: 95,
        last_ac_at: '2026-01-03T11:35:00Z',
        problems: [
          { is_solved: true, is_first_blood: true, wrong_tries: 0, solved_time_mins: 20 },
          { is_solved: true, is_first_blood: false, wrong_tries: 1, solved_time_mins: 55 },
        ],
      },
    ],
  };

  const page = await mountRanking(false, customRank, {
    selfUser: { id: 201, username: 'tester', nickname: '测试同学' },
  });

  // Default minutes mode
  expect(page.querySelectorAll('tbody td')[2]?.textContent).toBe('95');
  expect(page.textContent).toContain('95 分钟');

  // Switch to HH:MM mode
  findButton(page, '时:分')?.click();
  await vi.waitFor(() => {
    expect(page.querySelectorAll('tbody td')[2]?.textContent).toBe('01:35');
    expect(page.textContent).toContain('01:35');
    expect(page.textContent).not.toContain('95 分钟');
  });

  // Switch back to minutes mode
  findButton(page, '分')?.click();
  await vi.waitFor(() => {
    expect(page.querySelectorAll('tbody td')[2]?.textContent).toBe('95');
  });

  // Drag-to-scroll on right-hand problem column scrolls container and suppresses trailing click
  const scrollContainer = page.querySelector<HTMLElement>('.rank-scroll-container');
  const problemCell = page.querySelector<HTMLElement>('tbody td.rank-problem-col');
  const problemLink = page.querySelector<HTMLAnchorElement>(
    'thead a[href="/contests/1/problems/0"]',
  );
  const summaryCell = page.querySelector<HTMLElement>('tbody td.frozen-body-cell');
  if (!scrollContainer || !problemCell || !problemLink || !summaryCell) {
    throw new Error('Missing expected scoreboard elements for drag test');
  }
  scrollContainer.scrollLeft = 10;

  // Dragging inside summary column MUST NOT scroll
  summaryCell.dispatchEvent(
    new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 200 }),
  );
  window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 120 }));
  window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));
  expect(scrollContainer.scrollLeft).toBe(10);

  const linkClickSpy = vi.fn();
  problemLink.addEventListener('click', linkClickSpy);

  // Dragging inside problem column scrolls horizontally and suppresses synthetic click before reaching the link
  problemCell.dispatchEvent(
    new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 200 }),
  );
  window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 120 }));
  expect(scrollContainer.scrollLeft).toBe(90);
  window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));

  const suppressedClick = new MouseEvent('click', { bubbles: true, cancelable: true });
  problemLink.dispatchEvent(suppressedClick);
  expect(suppressedClick.defaultPrevented).toBe(true);
  expect(linkClickSpy).not.toHaveBeenCalled();

  // Normal click without drag reaches the link cleanly
  problemLink.dispatchEvent(
    new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 200 }),
  );
  window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));
  problemLink.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
  expect(linkClickSpy).toHaveBeenCalledTimes(1);
});

it('debounces search input by 150ms, clears immediately, cancels pending debounce on locate, and coalesces high-frequency drag moves via rAF', async () => {
  vi.useFakeTimers();
  const rafQueue: FrameRequestCallback[] = [];
  const rafSpy = vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) => {
    rafQueue.push(cb);
    return rafQueue.length;
  });
  const cancelRafSpy = vi.spyOn(window, 'cancelAnimationFrame').mockImplementation(() => {});

  try {
    const page = await mountRanking(true, rank, {
      selfUser: { id: 31, username: 'user-22', nickname: '姓名 22' },
    });

    // Manager problem cells use native target="_blank" links with resolved hrefs
    const waLink = page.querySelector<HTMLAnchorElement>(
      'tbody td.rank-problem-col a[target="_blank"][rel="noopener"]',
    );
    expect(waLink?.getAttribute('href')).toBe('/contests/1/submissions?user_id=11&problem_id=1');

    // Typing search query does not filter before 150ms debounce elapses
    const searchInput = page.querySelector<HTMLInputElement>(
      'input[aria-label="搜索用户名或姓名"]',
    );
    if (!searchInput) throw new Error('Missing search input');
    searchInput.value = 'user-2';
    searchInput.dispatchEvent(new Event('input'));
    await vi.advanceTimersByTimeAsync(100);
    expect(page.querySelectorAll('tbody tr')).toHaveLength(20);

    // After 150ms debounce, table filters cleanly
    await vi.advanceTimersByTimeAsync(50);
    expect(page.querySelectorAll('tbody tr')).toHaveLength(4);

    // Clearing input back to empty applies immediately without waiting 150ms
    searchInput.value = '';
    searchInput.dispatchEvent(new Event('input'));
    await Promise.resolve();
    await vi.waitFor(() => expect(page.querySelectorAll('tbody tr')).toHaveLength(20));

    // Typing a query that hides self and clicking "定位到我" before 150ms cancels pending debounce
    searchInput.value = 'user-1';
    searchInput.dispatchEvent(new Event('input'));
    await nextTick();
    findButton(page, '定位到我')?.click();
    await vi.advanceTimersByTimeAsync(200);
    expect(searchInput.value).toBe('');
    expect(page.querySelector('tbody tr.self-user-row.current-user-row')?.textContent).toContain(
      '姓名 22',
    );

    // High-frequency drag mousemove events within one frame coalesce into a single rAF write
    const scrollContainer = page.querySelector<HTMLElement>('.rank-scroll-container');
    const problemCell = page.querySelector<HTMLElement>('tbody td.rank-problem-col');
    if (!scrollContainer || !problemCell) throw new Error('Missing scroll elements');
    scrollContainer.scrollLeft = 0;

    problemCell.dispatchEvent(
      new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 300 }),
    );
    // Leading edge writes immediately and arms 1 rAF
    window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 250 }));
    expect(scrollContainer.scrollLeft).toBe(50);
    expect(rafSpy).toHaveBeenCalledTimes(1);

    // Subsequent moves within same frame are buffered without writing scrollLeft
    window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 220 }));
    window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 180 }));
    expect(scrollContainer.scrollLeft).toBe(50);

    // Flushing rAF applies the latest buffered scrollLeft once and re-arms
    rafQueue.shift()?.(16);
    expect(scrollContainer.scrollLeft).toBe(120);

    // Move again and release mouseup mid-frame -> final scrollLeft flushed and rAF cancelled
    window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 150 }));
    expect(scrollContainer.scrollLeft).toBe(120);
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));
    expect(scrollContainer.scrollLeft).toBe(150);
    expect(cancelRafSpy).toHaveBeenCalled();
  } finally {
    rafSpy.mockRestore();
    cancelRafSpy.mockRestore();
    vi.useRealTimers();
  }
});

it('reuses prepared table snapshot on quiet refresh while still updating timestamp and applying real score changes', async () => {
  const initial: Rank = {
    cached_at: '2026-01-03T12:00:00Z',
    server_time: '2026-01-03T12:00:00Z',
    cache_expires_at: '2026-01-03T12:00:00Z',
    problems: [{ display_seq: 0, problem_id: 1, title: 'First' }],
    rows: [
      {
        user_id: 10,
        username: 'user-1',
        nickname: '选手一',
        solved_count: 1,
        total_penalty_mins: 15,
        problems: [
          {
            is_solved: true,
            is_first_blood: true,
            wrong_tries: 0,
            solved_time_mins: 15,
            solved_submission_id: 777,
          },
        ],
      },
    ],
  };

  const page = await mountRanking(true, initial);
  const solvedLink = page.querySelector<HTMLAnchorElement>(
    'tbody td.rank-problem-col a[target="_blank"][rel="noopener"]',
  );
  expect(solvedLink?.getAttribute('href')).toBe('/submissions/777');

  // Switch to manual refresh mode so we can trigger deterministic reloads
  page.querySelector<HTMLInputElement>('#contest-rank-auto-refresh')?.click();
  await vi.waitFor(() => expect(findButton(page, '刷新')).toBeDefined());

  const initialRowEl = page.querySelector('tbody tr');
  const quietNext: Rank = {
    ...initial,
    cached_at: '2026-01-03T12:00:05Z',
    server_time: '2026-01-03T12:00:05Z',
    cache_expires_at: '2026-01-03T12:00:05Z',
    rows: initial.rows.map((r) => ({ ...r, problems: r.problems.map((c) => ({ ...c })) })),
  };
  fetchResponse.mockResolvedValueOnce(
    Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: quietNext }),
  );
  findButton(page, '刷新')?.click();
  await vi.waitFor(() => {
    expect(fetchResponse).toHaveBeenCalledTimes(2);
    expect(page.querySelector('[title="缓存时间：2026-01-03T12:00:05Z"]')).not.toBeNull();
  });
  expect(page.querySelector('tbody tr')).toBe(initialRowEl);

  // When a score actually changes, table reflects it immediately
  const updatedNext: Rank = {
    ...quietNext,
    cached_at: '2026-01-03T12:00:10Z',
    rows: [
      {
        ...initial.rows[0]!,
        nickname: '选手一-更新',
      },
    ],
  };
  fetchResponse.mockResolvedValueOnce(
    Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: updatedNext }),
  );
  findButton(page, '刷新')?.click();
  await vi.waitFor(() => expect(page.textContent).toContain('选手一-更新'));
});

it('skips re-rendering unchanged rows via v-memo on locate highlight while updating changed rank, verdict, and manager links', async () => {
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/contests/:contestId/rank', name: 'ContestRank', component: placeholder },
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
      { path: '/submissions/:submissionId', name: 'Submission', component: placeholder },
    ],
  });
  await router.push('/contests/1/rank');

  const problems: PreparedRankProblem[] = [
    {
      problemId: 101,
      displaySeq: 0,
      seqLabel: 'A',
      title: 'Two Sum',
      acCount: 2,
      scoredCount: 3,
      tooltip: 'Two Sum',
      ariaLabel: '题目 A Two Sum',
      route: { name: 'ContestProblem', params: { contestId: 1, seq: 0 } },
    },
  ];

  const badgeReads = [vi.fn(), vi.fn(), vi.fn()];
  function makeTrackedRow(
    idx: number,
    overrides?: Partial<{
      rank: number;
      tdSurfaceClass: string;
      primaryText: string;
      href: string;
    }>,
  ): PreparedRankRow {
    const rankNum = overrides?.rank ?? idx + 1;
    const row: PreparedRankRow = {
      rank: rankNum,
      user_id: 200 + idx,
      username: `u${idx + 1}`,
      nickname: `选手 ${idx + 1}`,
      solved_count: 1,
      total_penalty_mins: 15 + idx,
      last_ac_at: null,
      searchKey: `u${idx + 1}\0选手 ${idx + 1}`,
      hasScored: true,
      get rankBadgeClass() {
        badgeReads[idx]?.();
        return 'badge';
      },
      penaltyMinutesText: String(15 + idx),
      penaltyHhmmText: `00:${String(15 + idx).padStart(2, '0')}`,
      penaltyTooltip: '暂无 AC 记录',
      submissionsRoute: {
        name: 'ContestSubmissions',
        params: { contestId: 1 },
        query: { user_id: 200 + idx },
      },
      cells: [
        {
          attempts: 1,
          isFirstBlood: overrides?.tdSurfaceClass === 'rank-cell-fb',
          primaryText: overrides?.primaryText ?? '00:15',
          triesText: '1 try',
          tdSurfaceClass: overrides?.tdSurfaceClass ?? 'rank-cell-ac',
          innerTextClass: 'text-emerald-700',
          href: overrides?.href ?? `/submissions/${500 + idx}`,
        },
      ],
    };
    return row;
  }

  const rows = ref<PreparedRankRow[]>([makeTrackedRow(0), makeTrackedRow(1), makeTrackedRow(2)]);
  const selectedRank = ref<number | undefined>(undefined);
  const first = ref(0);
  const rowsPerPage = ref(20);

  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    render: () =>
      h(RankingTable, {
        contestId: 1,
        rows: rows.value,
        problems,
        showUsername: false,
        penaltyUnit: 'minutes',
        isDesktop: true,
        hasActiveFilter: false,
        selfUserId: 201,
        selectedRank: selectedRank.value,
        first: first.value,
        'onUpdate:first': (v: number) => {
          first.value = v;
        },
        rowsPerPage: rowsPerPage.value,
        'onUpdate:rowsPerPage': (v: number) => {
          rowsPerPage.value = v;
        },
      }),
  })
    .use(router)
    .use(PrimeVue);
  app.mount(container);
  await nextTick();

  expect(badgeReads.map((fn) => fn.mock.calls.length)).toEqual([1, 1, 1]);

  // Highlighting rank #2 updates ONLY row 2; rows 1 and 3 are skipped by v-memo
  selectedRank.value = 2;
  await nextTick();
  expect(badgeReads.map((fn) => fn.mock.calls.length)).toEqual([1, 2, 1]);
  expect(container.querySelectorAll('tbody tr')[1]?.classList.contains('current-user-row')).toBe(
    true,
  );

  // Clearing highlight updates ONLY row 2 again
  selectedRank.value = undefined;
  await nextTick();
  expect(badgeReads.map((fn) => fn.mock.calls.length)).toEqual([1, 3, 1]);

  // Updating row 2's rank, verdict (AC -> FB), and manager href renders immediately while skipping rows 1 & 3
  rows.value = [
    rows.value[0]!,
    makeTrackedRow(1, {
      rank: 9,
      tdSurfaceClass: 'rank-cell-fb',
      primaryText: '00:05',
      href: '/submissions/999',
    }),
    rows.value[2]!,
  ];
  await nextTick();
  expect(badgeReads.map((fn) => fn.mock.calls.length)).toEqual([1, 4, 1]);
  const updatedTr = container.querySelectorAll('tbody tr')[1];
  expect(updatedTr?.querySelector('td')?.textContent).toBe('9');
  expect(updatedTr?.querySelector('td.rank-problem-col.rank-cell-fb')).not.toBeNull();
  expect(updatedTr?.querySelector('td.rank-problem-col a')?.getAttribute('href')).toBe(
    '/submissions/999',
  );
});

it('clamps and syncs effectiveFirst when rows shrink or empty-then-grow and locates accurately after page-size change', async () => {
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/contests/:contestId/rank', name: 'ContestRank', component: placeholder },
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
    ],
  });
  await router.push('/contests/1/rank');

  const makeRows = (count: number): PreparedRankRow[] =>
    Array.from({ length: count }, (_, idx) => ({
      rank: idx + 1,
      user_id: 300 + idx,
      username: `u${idx + 1}`,
      nickname: `选手 ${idx + 1}`,
      solved_count: 0,
      total_penalty_mins: 0,
      last_ac_at: null,
      searchKey: `u${idx + 1}\0选手 ${idx + 1}`,
      hasScored: false,
      rankBadgeClass: 'badge',
      penaltyMinutesText: '0',
      penaltyHhmmText: '00:00',
      penaltyTooltip: '暂无 AC 记录',
      submissionsRoute: undefined,
      cells: [],
    }));

  const rows = ref<PreparedRankRow[]>(makeRows(25));
  const first = ref(20); // page 2 of 20/page
  const rowsPerPage = ref(20);

  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    render: () =>
      h(RankingTable, {
        contestId: 1,
        rows: rows.value,
        problems: [],
        showUsername: false,
        penaltyUnit: 'minutes',
        isDesktop: true,
        hasActiveFilter: false,
        first: first.value,
        'onUpdate:first': (v: number) => {
          first.value = v;
        },
        rowsPerPage: rowsPerPage.value,
        'onUpdate:rowsPerPage': (v: number) => {
          rowsPerPage.value = v;
        },
      }),
  })
    .use(router)
    .use(PrimeVue);
  app.mount(container);
  await nextTick();
  expect(container.querySelectorAll('tbody tr')).toHaveLength(5);
  expect(container.querySelector('tbody td')?.textContent).toBe('21');

  // Shrink from last page to single page (10 rows) -> first clamps and syncs back to 0
  rows.value = makeRows(10);
  await nextTick();
  expect(first.value).toBe(0);
  expect(container.querySelectorAll('tbody tr')).toHaveLength(10);
  expect(container.querySelector('tbody td')?.textContent).toBe('1');

  // Go to page 2 (first=10, pageSize=10), empty rows to 0 -> first clamps to 0, then grow back to 25 -> stays on page 1
  rowsPerPage.value = 10;
  rows.value = makeRows(25);
  first.value = 20;
  await nextTick();
  expect(container.querySelector('tbody td')?.textContent).toBe('21');

  rows.value = [];
  await nextTick();
  expect(first.value).toBe(0);
  expect(container.textContent).toContain('暂无排行数据');

  rows.value = makeRows(25);
  await nextTick();
  expect(first.value).toBe(0);
  expect(container.querySelectorAll('tbody tr')).toHaveLength(10);
  expect(container.querySelector('tbody td')?.textContent).toBe('1');

  // Full RankingComponent locate after changing page size to 10 (self is rank #15 -> page 2, rows 11..20)
  app.unmount();
  container.remove();

  const page = await mountRanking(false, rank, {
    selfUser: { id: 24, username: 'user-15', nickname: '姓名 15' },
  });
  // Switch rows per page from 20 -> 10 using Paginator dropdown
  const rppDropdown = page.querySelector<HTMLElement>('.p-paginator .p-paginator-rpp-dropdown');
  expect(rppDropdown).not.toBeNull();
  rppDropdown?.click();
  const opt = await vi.waitFor(() => {
    const found = Array.from(document.querySelectorAll<HTMLElement>('[role="option"]')).find(
      (el) => el.textContent?.trim() === '10',
    );
    expect(found).toBeDefined();
    return found!;
  });
  opt.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
  opt.click();
  await vi.waitFor(() => expect(page.querySelectorAll('tbody tr')).toHaveLength(10));

  findButton(page, '定位到我')?.click();
  await vi.waitFor(() => {
    expect(page.querySelector('tbody td')?.textContent).toBe('11');
    expect(page.querySelector('tbody tr.self-user-row.current-user-row')?.textContent).toContain(
      '姓名 15',
    );
  });
});
