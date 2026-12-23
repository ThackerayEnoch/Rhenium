import ToastService from 'primevue/toastservice';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { utils, writeFileXLSX, type WorkBook } from 'xlsx';
import type { components } from '@/api/generated/schema';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import RankingComponent from './RankingComponent.vue';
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

async function mountRanking(canManage: boolean, data = rank) {
  fetchResponse.mockResolvedValue(
    Response.json({ code: 'OK', message: 'success', trace_id: 'test', data }),
  );
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/contests/:contestId/rank', name: 'ContestRank', component: placeholder },
      {
        path: '/contests/:contestId/submissions',
        name: 'ContestSubmissions',
        component: placeholder,
      },
    ],
  });
  await router.push('/contests/1/rank');
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  const props = { contestId: 1, canManage, contestTitle: '课程/期末:*' };
  const session = createAuthSession(authApi);
  if (canManage) {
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
  await vi.waitFor(() => expect(container.querySelector('tbody tr')).not.toBeNull());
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
