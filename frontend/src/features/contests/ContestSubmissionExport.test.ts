import { afterAll, afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { createApp, defineComponent, h, ref, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import { markAuthResponseHandled } from '@/api/errors';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession, type AuthUser } from '@/features/auth/session';
import homeworkDetail from '@/themes/classic/pages/contests/homeworkDetail.vue';
import {
  buildSubmissionExportFilename,
  canExportContestSubmissions,
  useContestSubmissionExport,
} from './submissionExport';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

function makeUser(overrides: Partial<AuthUser> = {}): AuthUser {
  return {
    id: 10,
    username: 'staff',
    nickname: 'Staff',
    password_initialized: true,
    roles: ['teacher'],
    perms: [],
    ...overrides,
  };
}

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  app = undefined;
  root?.remove();
  root = undefined;
  fetchResponse.mockReset();
  vi.restoreAllMocks();
});

afterAll(() => vi.unstubAllGlobals());

describe('canExportContestSubmissions', () => {
  it('enforces ContestAdminRead, per-contest can_manage, and submission:view:all (honoring sysadmin)', () => {
    expect(canExportContestSubmissions(null, true)).toBe(false);
    expect(canExportContestSubmissions(makeUser({ roles: ['sysadmin'] }), false)).toBe(false);
    expect(canExportContestSubmissions(makeUser({ roles: ['sysadmin'] }), undefined)).toBe(false);
    expect(canExportContestSubmissions(makeUser({ roles: ['sysadmin'] }), true)).toBe(true);

    // Collaborator with submission:view:all only (missing ContestAdminRead)
    expect(canExportContestSubmissions(makeUser({ perms: ['submission:view:all'] }), true)).toBe(
      false,
    );

    // Collaborator with ContestAdminRead only (missing submission:view:all)
    expect(
      canExportContestSubmissions(
        makeUser({ perms: ['contest:create', 'contest:update', 'contest:view:all'] }),
        true,
      ),
    ).toBe(false);

    // Read-only contest:view:all viewer with submission:view:all (canManage = false)
    expect(
      canExportContestSubmissions(
        makeUser({ perms: ['contest:view:all', 'submission:view:all'] }),
        false,
      ),
    ).toBe(false);

    // Every valid ContestAdminRead grant + submission:view:all + canManage = true
    for (const readPerm of [
      'contest:create',
      'contest:update',
      'contest:update:all',
      'contest:update:custom',
      'contest:view:all',
    ]) {
      expect(
        canExportContestSubmissions(makeUser({ perms: [readPerm, 'submission:view:all'] }), true),
        readPerm,
      ).toBe(true);
    }
  });
});

describe('buildSubmissionExportFilename', () => {
  it('formats sanitized Chinese ZIP filenames for ac and all scopes with safe fallback', () => {
    expect(buildSubmissionExportFilename(12, '2026 春季赛', 'ac')).toBe(
      '比赛提交_2026_春季赛_仅AC.zip',
    );
    expect(buildSubmissionExportFilename(12, 'A/B:C*D?E<F>G|H', 'all')).toBe(
      '比赛提交_A_B_C_D_E_F_G_H_全部.zip',
    );
    expect(buildSubmissionExportFilename(42, '   .../::  ', 'ac')).toBe('比赛提交_竞赛42_仅AC.zip');
    expect(buildSubmissionExportFilename(42, undefined, 'all')).toBe('比赛提交_竞赛42_全部.zip');
    const longTitle = '测'.repeat(80);
    expect(buildSubmissionExportFilename(7, longTitle, 'ac')).toBe(
      `比赛提交_${'测'.repeat(60)}_仅AC.zip`,
    );
  });
});

describe('useContestSubmissionExport', () => {
  function mountHarness(initialId = 15, initialTitle = '算法竞赛') {
    const contestId = ref<number | undefined>(initialId);
    const contestTitle = ref<string | undefined>(initialTitle);
    let api!: ReturnType<typeof useContestSubmissionExport>;
    const Harness = defineComponent({
      setup() {
        api = useContestSubmissionExport(
          () => contestId.value,
          () => contestTitle.value,
        );
        return () => h('div', api.exportingScope.value ?? 'idle');
      },
    });
    const container = document.createElement('div');
    root = container;
    document.body.append(container);
    app = createApp({
      render: () => [h(Toast, { position: 'top-center' }), h(Harness)],
    })
      .use(PrimeVue)
      .use(ToastService);
    app.mount(container);
    return { contestId, contestTitle, api, container };
  }

  it('locks duplicate clicks while in flight, downloads with cache no-store, and revokes object URL', async () => {
    const requests: { url: string; cache: RequestCache }[] = [];
    let resolveFetch!: (response: Response) => void;
    fetchResponse.mockImplementation((request) => {
      requests.push({ url: request.url, cache: request.cache });
      return new Promise<Response>((resolve) => {
        resolveFetch = resolve;
      });
    });
    const createObjectURL = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:export-zip');
    const revokeObjectURL = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
    const downloads: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      downloads.push(this.download);
    });

    const { api } = mountHarness(15, '秋季赛');
    const first = api.exportScope('ac');
    const second = api.exportScope('all');

    expect(api.exporting.value).toBe(true);
    expect(api.exportingScope.value).toBe('ac');
    expect(requests).toHaveLength(1);
    expect(new URL(requests[0]!.url, 'http://localhost').pathname).toBe(
      '/api/admin/contests/15/submissions/export',
    );
    expect(new URL(requests[0]!.url, 'http://localhost').searchParams.get('scope')).toBe('ac');
    expect(requests[0]!.cache).toBe('no-store');

    resolveFetch(
      new Response(new Blob(['PK\x05\x06'], { type: 'application/zip' }), {
        status: 200,
        headers: { 'Content-Type': 'application/zip' },
      }),
    );
    await Promise.all([first, second]);

    expect(api.exporting.value).toBe(false);
    expect(api.exportingScope.value).toBeNull();
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(downloads).toEqual(['比赛提交_秋季赛_仅AC.zip']);
    await vi.waitFor(() => expect(revokeObjectURL).toHaveBeenCalledWith('blob:export-zip'));
  });

  it('aborts in-flight export on contest switch and unmount without stray download or toast', async () => {
    const signals: AbortSignal[] = [];
    const resolvers: ((response: Response) => void)[] = [];
    fetchResponse.mockImplementation((request) => {
      signals.push(request.signal);
      return new Promise<Response>((resolve) => {
        resolvers.push(resolve);
      });
    });
    const createObjectURL = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:aborted');
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

    const { contestId, api } = mountHarness(15, '秋季赛');
    const first = api.exportScope('all');
    expect(signals[0]?.aborted).toBe(false);

    // Switch contest mid-request
    contestId.value = 16;
    expect(signals[0]?.aborted).toBe(true);
    expect(api.exporting.value).toBe(false);
    resolvers[0]!(new Response(new Blob(['late']), { status: 200 }));
    await first;
    expect(createObjectURL).not.toHaveBeenCalled();
    expect(clickSpy).not.toHaveBeenCalled();
    expect(document.querySelector('.p-toast-message')).toBeNull();

    // Unmount mid-request
    const second = api.exportScope('ac');
    expect(signals[1]?.aborted).toBe(false);
    app?.unmount();
    app = undefined;
    expect(signals[1]?.aborted).toBe(true);
    resolvers[1]!(new Response(new Blob(['late-unmount']), { status: 200 }));
    await second;
    expect(createObjectURL).not.toHaveBeenCalled();
    expect(clickSpy).not.toHaveBeenCalled();
    expect(document.querySelector('.p-toast-message')).toBeNull();
  });

  it('surfaces 400/429 serverMessage, sanitizes 5xx errors, and suppresses auth-handled 401', async () => {
    const { api } = mountHarness(15, '秋季赛');

    fetchResponse.mockResolvedValueOnce(
      Response.json(
        {
          code: 'VALIDATION_FAILED',
          message: '待导出提交数量超过上限（最多 10000 条）',
          trace_id: 't1',
        },
        { status: 400 },
      ),
    );
    await api.exportScope('all');
    await vi.waitFor(() => {
      expect(document.body.textContent).toContain('待导出提交数量超过上限（最多 10000 条）');
    });

    fetchResponse.mockResolvedValueOnce(
      Response.json(
        {
          code: 'RATE_LIMIT_EXCEEDED',
          message: '当前导出任务较多，请稍后重试',
          trace_id: 't2',
        },
        { status: 429 },
      ),
    );
    await api.exportScope('ac');
    await vi.waitFor(() => {
      expect(document.body.textContent).toContain('当前导出任务较多，请稍后重试');
    });

    fetchResponse.mockResolvedValueOnce(
      Response.json(
        {
          code: 'INTERNAL_ERROR',
          message: 'database password leaked details',
          trace_id: 't3',
        },
        { status: 503 },
      ),
    );
    await api.exportScope('ac');
    await vi.waitFor(() => {
      expect(document.body.textContent).toContain('请求失败，请稍后重试');
    });
    expect(document.body.textContent).not.toContain('database password leaked details');

    const handled401 = Response.json(
      { code: 'AUTH_UNAUTHORIZED', message: '请先登录', trace_id: 't4' },
      { status: 401 },
    );
    markAuthResponseHandled(handled401);
    const toastCountBefore = document.querySelectorAll('.p-toast-message').length;
    fetchResponse.mockResolvedValueOnce(handled401);
    await api.exportScope('ac');
    expect(document.querySelectorAll('.p-toast-message')).toHaveLength(toastCountBefore);
  });
});

describe('homeworkDetail contest submissions export wiring', () => {
  async function mountContestSubmissions(user: AuthUser | null, canManage: boolean) {
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/contests/22') {
        return Response.json({
          code: 'OK',
          message: 'success',
          trace_id: 'test',
          data: {
            id: 22,
            title: '校赛决赛',
            description: '',
            access_mode: 'public',
            has_password: false,
            phase: 'running',
            start_time: '2026-01-01T00:00:00Z',
            end_time: '2026-01-01T05:00:00Z',
            updated_at: '2026-01-01T00:00:00Z',
            problem_count: 1,
            solved_count: 0,
            creator_username: 'admin',
            creator_nickname: 'Admin',
            is_registered: true,
            can_join: false,
            can_manage: canManage,
            can_edit_core: canManage,
          },
        });
      }
      if (pathname === '/api/contests/22/problems') {
        return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: [] });
      }
      if (pathname === '/api/contests/22/announcements') {
        return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: [] });
      }
      if (pathname === '/api/contests/22/clarifications/unread-count') {
        return Response.json({
          code: 'OK',
          message: 'success',
          trace_id: 'test',
          data: { unread_count: 0 },
        });
      }
      if (pathname === '/api/submissions') {
        return Response.json({
          code: 'OK',
          message: 'success',
          trace_id: 'test',
          data: { items: [], has_more: false },
        });
      }
      if (pathname === '/api/languages') {
        return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data: [] });
      }
      throw new Error(`Unexpected request: ${pathname}`);
    });

    const placeholder = { render: () => null };
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/contests', name: 'Contests', component: placeholder },
        { path: '/contests/:contestId', name: 'Contest', component: homeworkDetail },
        {
          path: '/contests/:contestId/problems',
          name: 'ContestProblems',
          component: homeworkDetail,
        },
        { path: '/contests/:contestId/rank', name: 'ContestRank', component: homeworkDetail },
        {
          path: '/contests/:contestId/submissions',
          name: 'ContestSubmissions',
          component: homeworkDetail,
          meta: { pageId: 'ContestSubmissions' },
        },
        {
          path: '/contests/:contestId/announcements',
          name: 'ContestAnnouncements',
          component: homeworkDetail,
        },
        {
          path: '/contests/:contestId/clarifications',
          name: 'Clarifications',
          component: homeworkDetail,
        },
        {
          path: '/contests/:contestId/problems/:seq',
          name: 'ContestProblem',
          component: placeholder,
        },
        { path: '/submissions/:submissionId', name: 'Submission', component: placeholder },
        { path: '/users/:userId', name: 'User', component: placeholder },
      ],
    });
    await router.push('/contests/22/submissions');

    const auth = createAuthSession(authApi);
    if (user) {
      auth.state.status = 'authenticated';
      auth.state.user = user;
    }

    const container = document.createElement('div');
    root = container;
    document.body.append(container);
    app = createApp({
      render: () => [h(Toast, { position: 'top-center' }), h(homeworkDetail)],
    })
      .use(router)
      .use(PrimeVue)
      .use(ToastService)
      .provide(authSessionKey, auth);
    app.mount(container);

    await vi.waitFor(() => expect(container.textContent).toContain('评测状态'));
    return container;
  }

  it.each([
    {
      label: 'collaborator with ContestAdminRead + submission:view:all',
      user: makeUser({ perms: ['contest:update', 'submission:view:all'] }),
      canManage: true,
      visible: true,
    },
    {
      label: 'sysadmin with can_manage',
      user: makeUser({ roles: ['sysadmin'], perms: [] }),
      canManage: true,
      visible: true,
    },
    {
      label: 'collaborator with submission:view:all only (no ContestAdminRead)',
      user: makeUser({ perms: ['submission:view:all'] }),
      canManage: true,
      visible: false,
    },
    {
      label: 'collaborator with ContestAdminRead lacking submission:view:all',
      user: makeUser({ perms: ['contest:update'] }),
      canManage: true,
      visible: false,
    },
    {
      label: 'read-only contest:view:all viewer with submission:view:all',
      user: makeUser({ perms: ['contest:view:all', 'submission:view:all'] }),
      canManage: false,
      visible: false,
    },
  ])('$label -> buttons visible: $visible', async ({ user, canManage, visible }) => {
    const container = await mountContestSubmissions(user, canManage);
    const labels = [...container.querySelectorAll('button')].map((button) =>
      button.textContent?.trim(),
    );
    expect(labels.includes('导出所有 AC 提交')).toBe(visible);
    expect(labels.includes('导出全部提交')).toBe(visible);
  });
});
