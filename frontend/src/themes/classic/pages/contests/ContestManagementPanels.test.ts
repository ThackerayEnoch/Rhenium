import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import ConfirmationService from 'primevue/confirmationservice';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { Contest } from '@/features/contests/api';
import ClarificationWorkspace from './ClarificationWorkspace.vue';
import HomeworkDetail from './homeworkDetail.vue';
import NotificationComponent from './NotificationComponent.vue';

vi.mock('md-editor-v3', () => ({
  MdEditor: {
    props: ['modelValue'],
    emits: ['update:modelValue'],
    template:
      '<textarea data-testid="md-editor" :value="modelValue" @input="$emit(\'update:modelValue\', $event.target.value)" />',
  },
  MdPreview: {
    props: ['modelValue'],
    template: '<div class="md-preview">{{ modelValue }}</div>',
  },
  config: vi.fn(),
}));

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

let app: App | undefined;
let root: HTMLElement | undefined;

function ok(data: unknown) {
  return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
}

function makeContest(overrides: Partial<Contest> = {}): Contest {
  return {
    id: 7,
    title: '春季校赛',
    creator_id: 1,
    creator_username: 'admin',
    creator_nickname: '管理员',
    access_mode: 'public',
    phase: 'running',
    start_time: '2026-12-26T00:00:00Z',
    end_time: '2026-12-27T00:00:00Z',
    server_time: '2026-12-26T12:00:00Z',
    updated_at: '2026-12-26T00:00:00Z',
    can_edit_core: true,
    can_manage: true,
    can_join: false,
    is_registered: false,
    is_visible: true,
    has_password: false,
    participant_count: 10,
    problem_count: 2,
    solved_count: 0,
    code_share: false,
    open_case_result: false,
    languages: [],
    ...overrides,
  };
}

async function mountWithAuth(path: string, perms: string[], render: () => ReturnType<typeof h>) {
  const placeholder = { render: () => null };
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/contests/:contestId', name: 'Contest', component: placeholder },
      { path: '/contests/:contestId/problems', name: 'ContestProblems', component: placeholder },
      { path: '/contests/:contestId/rank', name: 'ContestRank', component: placeholder },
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
      {
        path: '/contests/:contestId/clarifications/:threadId',
        name: 'Clarification',
        component: placeholder,
      },
    ],
  });
  await router.push(path);
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 1,
    username: 'admin',
    nickname: '管理员',
    password_initialized: true,
    roles: [],
    perms,
  };
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({ render })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .use(ConfirmationService)
    .provide(authSessionKey, auth);
  app.mount(container);
  return { container, router };
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

it('allows contest managers to publish announcements while keeping regular users read-only', async () => {
  const created: unknown[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/contests/7/announcements') return ok([]);
    if (pathname === '/api/admin/contests/7/announcements' && request.method === 'POST') {
      const body = await request.json();
      created.push(body);
      return ok({
        id: 1,
        contest_id: 7,
        author_id: 1,
        title: (body as { title: string }).title,
        content: (body as { content: string }).content,
        created_at: '2026-12-26T12:00:00Z',
        updated_at: '2026-12-26T12:00:00Z',
      });
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  // Regular user: read-only
  const userView = await mountWithAuth('/contests/7/announcements', [], () =>
    h(NotificationComponent, { contestId: 7, canManage: false }),
  );
  await vi.waitFor(() => expect(userView.container.textContent).toContain('暂无比赛公告'));
  const userPublishBtn = Array.from(userView.container.querySelectorAll('button')).find((el) =>
    el.textContent?.includes('发布公告'),
  );
  expect(userPublishBtn).toBeUndefined();
  app?.unmount();
  root?.remove();

  // Contest manager: can publish
  const adminView = await mountWithAuth('/contests/7/announcements', ['contest:update:all'], () =>
    h(NotificationComponent, { contestId: 7, canManage: true }),
  );
  const publishBtn = await vi.waitFor(() => {
    const btn = Array.from(adminView.container.querySelectorAll<HTMLButtonElement>('button')).find(
      (el) => el.textContent?.trim() === '发布公告',
    );
    if (!btn) throw new Error('Missing publish button');
    return btn;
  });
  publishBtn.click();

  const titleInput = await vi.waitFor(() => {
    const input = document.querySelector<HTMLInputElement>('#announcement-title');
    if (!input) throw new Error('Missing announcement title input');
    return input;
  });
  titleInput.value = 'B题样例勘误';
  titleInput.dispatchEvent(new Event('input'));
  const editor = document.querySelector<HTMLTextAreaElement>('[data-testid="md-editor"]');
  if (!editor) throw new Error('Missing markdown editor');
  editor.value = '输出末尾无需额外空格。';
  editor.dispatchEvent(new Event('input'));

  const submitBtn = Array.from(
    document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button[type="submit"]'),
  )[0];
  if (!submitBtn) throw new Error('Missing submit announcement button');
  await vi.waitFor(() => expect(submitBtn.disabled).toBe(false));
  submitBtn.click();

  await vi.waitFor(() => expect(created).toHaveLength(1));
  expect(created[0]).toEqual({ title: 'B题样例勘误', content: '输出末尾无需额外空格。' });
});

it('shows clarifications tab for managers and lets staff view, reply, and close contestant threads', async () => {
  const replies: unknown[] = [];
  const statusUpdates: unknown[] = [];
  const contest = makeContest({ can_manage: true, is_registered: false });

  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/contests/7') return ok(contest);
    if (pathname === '/api/contests/7/problems') {
      return ok([{ problem_id: 201, display_seq: 0, title: '热身题' }]);
    }
    if (pathname === '/api/contests/7/clarifications') {
      return ok([
        {
          id: 11,
          contest_id: 7,
          user_id: 99,
          username: 'stu99',
          nickname: '张三',
          student_no: '20260099',
          problem_id: 201,
          problem_display_seq: 0,
          problem_title: '热身题',
          title: 'A 题范围疑问',
          status: 0,
          admin_unread_count: 1,
          user_unread_count: 0,
          last_replied_by: 99,
          last_message_at: '2026-12-26T12:00:00Z',
          created_at: '2026-12-26T11:55:00Z',
          updated_at: '2026-12-26T12:00:00Z',
        },
      ]);
    }
    if (pathname === '/api/contests/7/clarifications/11' && request.method === 'GET') {
      return ok({
        thread: {
          id: 11,
          contest_id: 7,
          user_id: 99,
          username: 'stu99',
          nickname: '张三',
          student_no: '20260099',
          problem_id: 201,
          problem_display_seq: 0,
          problem_title: '热身题',
          title: 'A 题范围疑问',
          status: 0,
          admin_unread_count: 0,
          user_unread_count: 0,
          last_replied_by: 99,
          last_message_at: '2026-12-26T12:00:00Z',
          created_at: '2026-12-26T11:55:00Z',
          updated_at: '2026-12-26T12:00:00Z',
        },
        messages: [
          {
            id: 101,
            thread_id: 11,
            sender_id: 99,
            sender_username: 'stu99',
            sender_nickname: '张三',
            is_from_admin: false,
            content: '请问 n 最大是多少？',
            created_at: '2026-12-26T11:55:00Z',
          },
        ],
      });
    }
    if (pathname === '/api/contests/7/clarifications/11/messages' && request.method === 'POST') {
      const body = await request.json();
      replies.push(body);
      return ok({
        id: 102,
        thread_id: 11,
        sender_id: 1,
        sender_username: 'admin',
        sender_nickname: '管理员',
        is_from_admin: true,
        content: (body as { content: string }).content,
        created_at: '2026-12-26T12:02:00Z',
      });
    }
    if (pathname === '/api/admin/contests/7/clarifications/11/status' && request.method === 'PUT') {
      statusUpdates.push(await request.json());
      return ok(null);
    }
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });

  // Verify HomeworkDetail exposes the Clarifications tab with unread admin badge to managers
  const shell = await mountWithAuth('/contests/7', ['contest:update:all'], () => h(HomeworkDetail));
  await vi.waitFor(() => {
    expect(shell.container.textContent).toContain('答疑');
    expect(shell.container.querySelector('.p-badge')?.textContent?.trim()).toBe('1');
  });
  app?.unmount();
  root?.remove();

  // Verify ClarificationWorkspace in embedded mode auto-selects unread thread, replies, and closes
  const { container } = await mountWithAuth(
    '/contests/7/clarifications',
    ['contest:update:all'],
    () => h(ClarificationWorkspace, { contest, mode: 'embedded' }),
  );
  await vi.waitFor(() => expect(container.textContent).toContain('A 题范围疑问'));
  await vi.waitFor(() => expect(container.textContent).toContain('请问 n 最大是多少？'));
  expect(container.textContent).toContain('张三 (20260099)');

  const replyBox = container.querySelector<HTMLTextAreaElement>('textarea');
  if (!replyBox) throw new Error('Missing reply textarea');
  replyBox.value = '请参考题面，n <= 10^5。';
  replyBox.dispatchEvent(new Event('input'));

  const sendBtn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '发送回复',
  );
  if (!sendBtn) throw new Error('Missing send reply button');
  await vi.waitFor(() => expect(sendBtn.disabled).toBe(false));
  sendBtn.click();

  await vi.waitFor(() => expect(replies).toHaveLength(1));
  expect(replies[0]).toEqual({ content: '请参考题面，n <= 10^5。' });

  const closeBtn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '关闭答疑',
  );
  if (!closeBtn) throw new Error('Missing close clarification button');
  closeBtn.click();

  await vi.waitFor(() => expect(statusUpdates).toHaveLength(1));
  expect(statusUpdates[0]).toEqual({ status: 2 });
});
