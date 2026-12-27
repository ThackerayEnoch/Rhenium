import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import IssueDetail from './IssueDetail.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

it('renders user avatars for issue author, comments, and reply box with fallback on load error', async () => {
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/site/feature-policy') {
      return Response.json({
        code: 'OK',
        data: { allow_issue_feedback: true, allow_avatar_upload: true },
      });
    }
    if (pathname === '/api/issues/5') {
      return Response.json({
        code: 'OK',
        data: {
          id: 5,
          user_id: 10,
          title: '评测样例显示问题',
          description: '样例换行异常',
          status: 0,
          is_visible: true,
          priority: 1,
          created_at: '2026-12-26T09:00:00Z',
          updated_at: '2026-12-26T09:00:00Z',
          author: { id: 10, username: 'alice', nickname: 'Alice' },
          tags: [],
          comment_count: 1,
          comments: [
            {
              id: 21,
              issue_id: 5,
              user_id: 11,
              content: '已收到，正在排查。',
              created_at: '2026-12-26T09:05:00Z',
              updated_at: '2026-12-26T09:05:00Z',
            },
          ],
        },
      });
    }
    if (pathname === '/api/users/10') {
      return Response.json({
        code: 'OK',
        data: {
          id: 10,
          username: 'alice',
          nickname: 'Alice',
          avatar_url: '/api/uploads/avatar/alice.png',
        },
      });
    }
    if (pathname === '/api/users/11') {
      return Response.json({
        code: 'OK',
        data: {
          id: 11,
          username: 'bob',
          nickname: 'Bob',
          avatar_url: '/api/uploads/avatar/bob.png',
        },
      });
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });

  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/issues', name: 'Issues', component: placeholder },
      { path: '/issues/:issueId', name: 'Issue', component: IssueDetail },
      { path: '/users/:userId', name: 'User', component: placeholder },
    ],
  });
  await router.push('/issues/5');

  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 12,
    username: 'me',
    nickname: 'Me',
    avatar_url: '/api/uploads/avatar/me.png',
    password_initialized: true,
    roles: ['user'],
    perms: ['user:update:nickname', 'problem:view', 'contest:view', 'notice:view'],
  };

  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(IssueDetail)
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  app.mount(container);

  await vi.waitFor(() => {
    const srcs = Array.from(container.querySelectorAll<HTMLImageElement>('img')).map((img) =>
      img.getAttribute('src'),
    );
    expect(srcs).toContain('/api/uploads/avatar/alice.png');
    expect(srcs).toContain('/api/uploads/avatar/bob.png');
    expect(srcs).toContain('/api/uploads/avatar/me.png');
  });

  // Trigger image load failure on commenter avatar and verify graceful fallback
  const bobImg = container.querySelector<HTMLImageElement>(
    'img[src="/api/uploads/avatar/bob.png"]',
  );
  if (!bobImg) throw new Error('Missing commenter avatar image');
  bobImg.dispatchEvent(new Event('error'));
  await vi.waitFor(() =>
    expect(container.querySelector('img[src="/api/uploads/avatar/bob.png"]')).toBeNull(),
  );
  expect(container.querySelector('.pi-user')).not.toBeNull();
});
