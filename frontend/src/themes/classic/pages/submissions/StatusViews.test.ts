import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { JudgeStatus, Submission, SubmissionDetail } from '@/features/submissions/api';
import StatusIndex from './StatusIndex.vue';
import StatusDetail from './StatusDetail.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

const legacyLanguage = 'C++ 11 (Legacy)';
const submission: Submission = {
  submit_id: 1,
  problem_id: 9,
  problem_title: '题目九',
  user_id: 5,
  username: 'alice',
  nickname: 'Alice',
  language_id: 48,
  language_name: legacyLanguage,
  status: 0,
  time_ms: 5,
  memory_kb: 256,
  code_bytes: 32,
  created_at: '2026-01-01T00:00:00Z',
};

let app: App | undefined;
let root: HTMLElement | undefined;

async function mountStatus(
  path: string,
  responses: Record<string, unknown>,
  contestId?: number,
  options?: { contestTitle?: string; canExportSubmissions?: boolean },
) {
  fetchResponse.mockImplementation(async (request) => {
    const pathname = new URL(request.url, 'http://localhost').pathname;
    if (!(pathname in responses)) throw new Error(`Unexpected request: ${pathname}`);
    const result = responses[pathname];
    if (result instanceof Response) return result.clone();
    return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: result });
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/submissions', name: 'Submissions', component: StatusIndex },
      { path: '/submissions/:submissionId', name: 'Submission', component: StatusDetail },
      { path: '/problems/:problemId', name: 'Problem', component: StatusIndex },
      { path: '/users/:userId', name: 'User', component: StatusIndex },
      {
        path: '/contests/:contestId/submissions',
        name: 'ContestSubmissions',
        component: StatusIndex,
      },
      {
        path: '/contests/:contestId/problems/:seq',
        name: 'ContestProblem',
        component: StatusIndex,
      },
    ],
  });
  await router.push(path);
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    render: () => [
      h(Toast, { position: 'top-center' }),
      path === '/submissions' || path.startsWith('/submissions?') || contestId !== undefined
        ? h(StatusIndex, {
            contestId,
            contestTitle: options?.contestTitle,
            canExportSubmissions: options?.canExportSubmissions,
          })
        : h(StatusDetail),
    ],
  })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, createAuthSession(authApi));
  app.mount(container);
  return container;
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

it('renders a single problem column using trimmed display IDs and numeric fallbacks', async () => {
  const page = await mountStatus('/submissions', {
    '/api/submissions': {
      items: [
        { ...submission, problem_display_id: ' P1000 ' },
        { ...submission, submit_id: 2, problem_display_id: ' ' },
        { ...submission, submit_id: 3 },
      ],
      has_more: false,
    },
    '/api/languages': [],
  });
  await vi.waitFor(() => {
    const links = [...page.querySelectorAll('tbody a[href="/problems/9"]')];
    expect(links.map((link) => link.textContent)).toEqual(['P1000 题目九', '9 题目九', '9 题目九']);
    expect(
      [...page.querySelectorAll('th')].filter((cell) => cell.textContent === '题目'),
    ).toHaveLength(1);
  });
});

it('uses contest letters in the same problem column when a lineup entry is available', async () => {
  const page = await mountStatus(
    '/contests/2/submissions',
    {
      '/api/contests/2/problems': [{ problem_id: 9, display_seq: 0 }],
      '/api/submissions': {
        items: [
          { ...submission, contest_id: 2, problem_display_id: 'P1000' },
          {
            ...submission,
            contest_id: 2,
            submit_id: 2,
            problem_id: 10,
            problem_display_id: 'P1001',
          },
        ],
        has_more: false,
      },
      '/api/languages': [],
    },
    2,
  );
  await vi.waitFor(() => {
    expect(page.querySelector('tbody a[href="/contests/2/problems/0"]')?.textContent).toBe(
      'A 题目九',
    );
    expect(page.querySelectorAll('tbody tr')[1]?.textContent).toContain('P1001 题目九');
  });
});

afterAll(() => vi.unstubAllGlobals());

it('shows nicknames and historical language names with username and catalog fallbacks', async () => {
  const page = await mountStatus('/submissions', {
    '/api/submissions': {
      items: [
        submission,
        {
          ...submission,
          submit_id: 2,
          user_id: 6,
          username: 'bob',
          nickname: '',
          language_id: 7,
          language_name: '',
        },
        {
          ...submission,
          submit_id: 3,
          language_id: 7,
          language_name: 'C++ 11 With O2',
        },
      ],
      has_more: false,
    },
    '/api/languages': [{ id: 7, name: 'C 11' }],
  });
  await vi.waitFor(() => {
    expect(page.querySelector('a[href="/users/5"]')?.textContent).toBe('Alice');
    expect(page.querySelector('a[href="/users/6"]')?.textContent).toBe('bob');
    expect(page.querySelector('a[href="/submissions/1"]')?.textContent).toBe(legacyLanguage);
    expect(page.querySelector('a[href="/submissions/2"]')?.textContent).toBe('C');
    expect(page.querySelector('a[href="/submissions/3"]')?.textContent).toBe('C++ With O2');
  });
});

it.each([
  { status: 0, languageId: 48, languageName: legacyLanguage, expected: legacyLanguage },
  { status: -2, languageId: 48, languageName: legacyLanguage, expected: legacyLanguage },
  { status: 0, languageId: 7, languageName: '', expected: 'Python 3' },
] satisfies { status: JudgeStatus; languageId: number; languageName: string; expected: string }[])(
  'shows $expected in the details for verdict $status',
  async ({ status, languageId, languageName, expected }) => {
    const detail: SubmissionDetail = {
      ...submission,
      status,
      language_id: languageId,
      language_name: languageName,
      can_view_code: false,
      can_view_cases: false,
      can_view_error: false,
    };
    const page = await mountStatus('/submissions/1', {
      '/api/submissions/1': detail,
      '/api/problems/9': { title: submission.problem_title },
      '/api/users/5': { nickname: submission.nickname },
      '/api/languages': [{ id: 7, name: 'Python 3' }],
    });
    await vi.waitFor(() => {
      expect(page.textContent?.replace(/\s+/g, ' ')).toContain(`语言: ${expected} 作者:`);
    });
  },
);

it.each([
  { name: 'C++ 11', label: 'C++', grammar: 'cpp' },
  { name: 'C++ 11 With O2', label: 'C++ With O2', grammar: 'cpp' },
  { name: 'C 11', label: 'C', grammar: 'c' },
  { name: 'C 11 With O2', label: 'C With O2', grammar: 'c' },
])(
  'shows $label and highlights $grammar source in the details',
  async ({ name, label, grammar }) => {
    const detail: SubmissionDetail = {
      ...submission,
      language_name: name,
      code: 'int main() { return 0; }',
      can_view_code: true,
      can_view_cases: false,
      can_view_error: false,
    };
    const page = await mountStatus('/submissions/1', {
      '/api/submissions/1': detail,
      '/api/problems/9': { title: submission.problem_title },
      '/api/users/5': { nickname: submission.nickname },
      '/api/languages': [],
    });
    await vi.waitFor(() => {
      expect(page.textContent?.replace(/\s+/g, ' ')).toContain(`语言: ${label} 作者:`);
      expect(page.querySelector(`code.language-${grammar} .token.keyword`)?.textContent).toBe(
        'int',
      );
    });
  },
);

it('reports a load failure remotely from the layout and preserves retry and back navigation', async () => {
  const responses: Record<string, unknown> = {
    '/api/languages': [],
    '/api/submissions/1': Response.json(
      { code: 'UNAVAILABLE', message: 'internal diagnostic' },
      { status: 503 },
    ),
  };
  const page = await mountStatus('/submissions/1', responses);
  await vi.waitFor(() => {
    expect(document.querySelector('.p-toast-top-center')?.textContent).toContain(
      '请求失败，请稍后重试',
    );
  });
  expect(document.body.textContent).not.toContain('internal diagnostic');
  expect(page.querySelector('[role="alert"]')).toBeNull();
  expect(page.querySelector('a[href="/submissions"]')?.textContent).toContain('返回提交列表');
  const retry = [...page.querySelectorAll('button')].find(
    (button) => button.textContent?.trim() === '重试',
  );
  if (!retry) throw new Error('Missing submission retry button');
  responses['/api/submissions/1'] = {
    ...submission,
    can_view_code: false,
    can_view_cases: false,
    can_view_error: false,
  };
  retry.click();
  await vi.waitFor(() => expect(page.textContent).toContain(legacyLanguage));
});

it.each([
  { path: '/submissions', hint: '从题目列表选择一道题提交' },
  { path: '/contests/2/submissions', contestId: 2, hint: '在比赛题目中选择一道题提交' },
])(
  'shows an empty submissions card with contextual guidance on $path',
  async ({ path, contestId, hint }) => {
    const page = await mountStatus(
      path,
      {
        '/api/submissions': { items: [], has_more: false },
        '/api/contests/2/problems': [],
        '/api/languages': [],
      },
      contestId,
    );
    await vi.waitFor(() => {
      const empty = page.querySelector('tbody .p-card');
      expect(empty?.querySelector('h2')?.textContent).toBe('暂无提交记录');
      expect(empty?.querySelector('.pi-inbox')).not.toBeNull();
      expect(empty?.textContent).toContain(hint);
    });
  },
);

it('forwards problem_id from URL, shows active chip, preserves it across paging, and allows updating or clearing', async () => {
  const queries: { problemId: string | null; cursor: string | null }[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/api/languages') {
      return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: [] });
    }
    if (url.pathname === '/api/submissions') {
      const pid = url.searchParams.get('problem_id');
      queries.push({ problemId: pid, cursor: url.searchParams.get('cursor') });
      return Response.json({
        code: 'OK',
        message: 'success',
        trace_id: 'test',
        data: {
          items: [
            {
              ...submission,
              submit_id: 100,
              problem_id: pid ? Number(pid) : 9,
              problem_title: pid ? `题目 ${pid}` : '全部题目',
            },
          ],
          has_more: true,
          next_cursor: 55,
        },
      });
    }
    throw new Error(`Unexpected request: ${url.pathname}`);
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/submissions', name: 'Submissions', component: StatusIndex },
      { path: '/submissions/:submissionId', name: 'Submission', component: StatusDetail },
      { path: '/problems/:problemId', name: 'Problem', component: StatusIndex },
      { path: '/users/:userId', name: 'User', component: StatusIndex },
    ],
  });
  await router.push('/submissions?problem_id=2521');
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    render: () => [h(Toast, { position: 'top-center' }), h(StatusIndex)],
  })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, createAuthSession(authApi));
  app.mount(container);

  await vi.waitFor(() => {
    expect(queries[0]).toEqual({ problemId: '2521', cursor: null });
    expect(container.textContent).toContain('题目 #2521');
    const next = container.querySelector<HTMLButtonElement>('button[aria-label="下一页"]');
    expect(next?.disabled).toBe(false);
  });

  // Next page preserves problem_id=2521 alongside cursor=55
  container.querySelector<HTMLButtonElement>('button[aria-label="下一页"]')?.click();
  await vi.waitFor(() => expect(queries.at(-1)).toEqual({ problemId: '2521', cursor: '55' }));

  // Update problem filter via input form -> resets cursor & filters by 3001
  const input = container.querySelector<HTMLInputElement>('input[aria-label="按题目 ID 筛选"]');
  if (!input) throw new Error('Missing problem filter input');
  input.value = '3001';
  input.dispatchEvent(new Event('input'));
  container.querySelector<HTMLButtonElement>('button[aria-label="筛选题目"]')?.click();
  await vi.waitFor(() => {
    expect(queries.at(-1)).toEqual({ problemId: '3001', cursor: null });
    expect(container.textContent).toContain('题目 #3001');
  });

  // Clear filter -> omits problem_id
  container.querySelector<HTMLButtonElement>('button[aria-label="清除题目筛选"]')?.click();
  await vi.waitFor(() => {
    expect(queries.at(-1)).toEqual({ problemId: null, cursor: null });
    expect(container.querySelector('button[aria-label="清除题目筛选"]')).toBeNull();
  });
});

it('retains problem_id and resets cursor when toggling mine on and off from page two', async () => {
  const queries: { problemId: string | null; cursor: string | null; mine: string | null }[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/api/languages') {
      return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: [] });
    }
    if (url.pathname === '/api/submissions') {
      queries.push({
        problemId: url.searchParams.get('problem_id'),
        cursor: url.searchParams.get('cursor'),
        mine: url.searchParams.get('mine'),
      });
      return Response.json({
        code: 'OK',
        message: 'success',
        trace_id: 'test',
        data: { items: [{ ...submission, problem_id: 2521 }], has_more: true, next_cursor: 88 },
      });
    }
    throw new Error(`Unexpected request: ${url.pathname}`);
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/submissions', name: 'Submissions', component: StatusIndex },
      { path: '/submissions/:submissionId', name: 'Submission', component: StatusDetail },
      { path: '/problems/:problemId', name: 'Problem', component: StatusIndex },
      { path: '/users/:userId', name: 'User', component: StatusIndex },
    ],
  });
  await router.push('/submissions?problem_id=2521');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 5,
    username: 'alice',
    nickname: 'Alice',
    password_initialized: true,
    roles: ['user'],
    perms: [],
  };
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({ render: () => [h(Toast, { position: 'top-center' }), h(StatusIndex)] })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  app.mount(container);

  await vi.waitFor(() => {
    expect(queries[0]).toEqual({ problemId: '2521', cursor: null, mine: null });
    expect(
      container.querySelector<HTMLButtonElement>('button[aria-label="下一页"]')?.disabled,
    ).toBe(false);
  });
  // Go to page 2 (cursor=88)
  container.querySelector<HTMLButtonElement>('button[aria-label="下一页"]')?.click();
  await vi.waitFor(() =>
    expect(queries.at(-1)).toEqual({ problemId: '2521', cursor: '88', mine: null }),
  );
  // Toggle mine ON -> retains problem_id=2521, resets cursor, sets mine=true
  const mineToggle = container.querySelector<HTMLInputElement>('input[aria-label="只显示自己"]');
  if (!mineToggle) throw new Error('Missing mine toggle');
  mineToggle.click();
  await vi.waitFor(() => {
    expect(router.currentRoute.value.query).toEqual({ problem_id: '2521', mine: 'true' });
    expect(queries.at(-1)).toEqual({ problemId: '2521', cursor: null, mine: 'true' });
  });
  // Toggle mine OFF -> retains problem_id=2521, removes mine
  mineToggle.click();
  await vi.waitFor(() => {
    expect(router.currentRoute.value.query).toEqual({ problem_id: '2521' });
    expect(queries.at(-1)).toEqual({ problemId: '2521', cursor: null, mine: null });
  });
});

it('shows contest submission export buttons only when contestId and canExportSubmissions are set, and downloads with in-flight lock', async () => {
  const globalPage = await mountStatus(
    '/submissions',
    {
      '/api/submissions': { items: [], has_more: false },
      '/api/languages': [],
    },
    undefined,
    { canExportSubmissions: true },
  );
  await vi.waitFor(() => expect(globalPage.textContent).toContain('评测状态'));
  expect(globalPage.textContent).not.toContain('导出所有 AC 提交');
  expect(globalPage.textContent).not.toContain('导出全部提交');
  app?.unmount();
  root?.remove();

  const hiddenContestPage = await mountStatus(
    '/contests/2/submissions',
    {
      '/api/contests/2/problems': [],
      '/api/submissions': { items: [], has_more: false },
      '/api/languages': [],
    },
    2,
    { contestTitle: '校赛', canExportSubmissions: false },
  );
  await vi.waitFor(() => expect(hiddenContestPage.textContent).toContain('评测状态'));
  expect(hiddenContestPage.textContent).not.toContain('导出所有 AC 提交');
  app?.unmount();
  root?.remove();

  let resolveExport!: (response: Response) => void;
  const exportRequests: string[] = [];
  const createObjectURL = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:status-export');
  const revokeObjectURL = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
  const downloads: string[] = [];
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    downloads.push(this.download);
  });

  const page = await mountStatus(
    '/contests/2/submissions',
    {
      '/api/contests/2/problems': [],
      '/api/submissions': { items: [], has_more: false },
      '/api/languages': [],
    },
    2,
    { contestTitle: '校赛热身', canExportSubmissions: true },
  );
  fetchResponse.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/api/admin/contests/2/submissions/export') {
      exportRequests.push(url.search);
      return new Promise<Response>((resolve) => {
        resolveExport = resolve;
      });
    }
    if (url.pathname === '/api/contests/2/problems' || url.pathname === '/api/languages') {
      return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: [] });
    }
    if (url.pathname === '/api/submissions') {
      return Response.json({
        code: 'OK',
        message: 'success',
        trace_id: 'test',
        data: { items: [], has_more: false },
      });
    }
    throw new Error(`Unexpected request: ${url.pathname}`);
  });

  await vi.waitFor(() => expect(page.textContent).toContain('导出所有 AC 提交'));
  const acBtn = [...page.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '导出所有 AC 提交',
  );
  const allBtn = [...page.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '导出全部提交',
  );
  if (!acBtn || !allBtn) throw new Error('Missing export buttons');

  acBtn.click();
  await vi.waitFor(() => {
    expect(acBtn.disabled).toBe(true);
    expect(allBtn.disabled).toBe(true);
  });
  allBtn.click();
  expect(exportRequests).toEqual(['?scope=ac']);

  resolveExport(
    new Response(new Blob(['zip-bytes'], { type: 'application/zip' }), {
      status: 200,
      headers: { 'Content-Type': 'application/zip' },
    }),
  );
  await vi.waitFor(() => {
    expect(acBtn.disabled).toBe(false);
    expect(allBtn.disabled).toBe(false);
  });
  expect(createObjectURL).toHaveBeenCalledTimes(1);
  expect(downloads).toEqual(['比赛提交_校赛热身_仅AC.zip']);
  await vi.waitFor(() => expect(revokeObjectURL).toHaveBeenCalledWith('blob:status-export'));
  vi.restoreAllMocks();
});
