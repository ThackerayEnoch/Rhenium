import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter, RouterView } from 'vue-router';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { ProblemDetail } from '@/features/problems/api';
import {
  createSubmissionWorkspace,
  submissionWorkspaceKey,
} from '@/features/submissions/workspace';
import ProblemPage from './ProblemPage.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

const publicProblem: ProblemDetail = {
  id: 2,
  title: '公开测试题',
  examples: [],
  languages: [],
  tags: [],
  time_limit_ms: 1000,
  memory_limit_mb: 128,
  stack_limit_mb: 128,
  ac_count: 0,
  ce_count: 0,
  mle_count: 0,
  re_count: 0,
  submission_count: 0,
  tle_count: 0,
  wa_count: 0,
  code_share: false,
  is_solved: false,
  judge_case_mode: 'fail_fast',
  judge_mode: 'default',
  creator_nickname: ' 题库作者 ',
  creator_username: 'author',
  judge_version: 1,
  open_case_result: false,
  remove_end_blank: true,
  visibility: 1,
};

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

it('notifies once on a hidden problem, keeps the catalog link usable, and renders a public problem', async () => {
  const message = '此题目未公开。';
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/problems/1') {
      return Response.json({ code: 'PROBLEM_HIDDEN', message }, { status: 403 });
    }
    if (pathname === '/api/problems/2') {
      return Response.json({ code: 'OK', data: publicProblem });
    }
    if (pathname === '/api/problems/2/statistics') {
      return Response.json({ code: 'OK', data: { ...publicProblem, problem_id: 2 } });
    }
    if (pathname === '/api/system/feature-policy') {
      return Response.json({ code: 'OK', data: { allow_submission: true } });
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/problems', component: { render: () => h('h1', '题库') } },
      { path: '/problems/:problemId', component: ProblemPage },
    ],
  });
  await router.push('/problems/1');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'reader',
    nickname: 'Reader',
    password_initialized: true,
    roles: [],
    perms: [],
  };
  const workspace = createSubmissionWorkspace(auth);
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({ render: () => [h(Toast, { position: 'top-center' }), h(RouterView)] })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth)
    .provide(submissionWorkspaceKey, workspace);
  app.onUnmount(workspace.dispose);
  const vueError = vi.fn();
  app.config.errorHandler = vueError;
  const toast = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(container);

  const backToCatalog = await vi.waitFor(() => {
    const link = container.querySelector<HTMLAnchorElement>('a[href="/problems"]');
    if (!link) throw new Error('Missing catalog link');
    expect(link.textContent).toContain('返回题库');
    return link;
  });
  expect(vueError).not.toHaveBeenCalled();
  expect(toast).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ severity: 'error', summary: message }),
  );
  expect(document.querySelector('.p-toast-top-center [role="alert"]')?.textContent).toContain(
    message,
  );
  expect(container.textContent).not.toContain('页面暂时无法显示');

  backToCatalog.click();
  await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/problems'));
  await router.push('/problems/2');
  await vi.waitFor(() => expect(container.querySelector('h1')?.textContent).toBe('公开测试题'));
  expect(container.querySelector('dl dd')?.textContent?.trim()).toBe('题库作者');
  expect(vueError).not.toHaveBeenCalled();
  expect(toast).toHaveBeenCalledTimes(1);
});
