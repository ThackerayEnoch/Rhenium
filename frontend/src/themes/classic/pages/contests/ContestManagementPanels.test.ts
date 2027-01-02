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

const mdEditorHooks = vi.hoisted(() => ({
  uploadHandlers: new Map<string, (files: File[], cb: (urls: string[]) => void) => void>(),
  setValueHandlers: new Map<string, (value: string) => void>(),
}));

vi.mock('md-editor-v3', () => ({
  MdEditor: {
    props: ['id', 'modelValue', 'disabled'],
    emits: ['update:modelValue', 'onUploadImg'],
    mounted(this: { id?: string; $emit: (event: string, ...args: unknown[]) => void }) {
      if (this.id) {
        mdEditorHooks.uploadHandlers.set(this.id, (files, cb) =>
          this.$emit('onUploadImg', files, cb),
        );
        mdEditorHooks.setValueHandlers.set(this.id, (value) =>
          this.$emit('update:modelValue', value),
        );
      }
    },
    beforeUnmount(this: { id?: string }) {
      if (this.id) {
        mdEditorHooks.uploadHandlers.delete(this.id);
        mdEditorHooks.setValueHandlers.delete(this.id);
      }
    },
    template:
      '<textarea data-testid="md-editor" :data-editor-id="id" :disabled="disabled" :value="modelValue" @input="$emit(\'update:modelValue\', $event.target.value)" />',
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
    if (pathname === '/api/contests/7/announcements') return ok([]);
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
          avatar_url: '/api/uploads/avatar/stu99.png',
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
          avatar_url: '/api/uploads/avatar/stu99.png',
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
            sender_avatar_url: '/api/uploads/avatar/stu99.png',
            is_from_admin: false,
            content: '请问 n 最大是多少？\n\n![题面截图](/api/uploads/contest/sample.png)',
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
        sender_avatar_url: '/api/uploads/avatar/admin.png',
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
  expect(container.textContent).toContain('![题面截图](/api/uploads/contest/sample.png)');
  const avatarImgs = Array.from(container.querySelectorAll<HTMLImageElement>('img')).filter(
    (img) => img.getAttribute('src') === '/api/uploads/avatar/stu99.png',
  );
  expect(avatarImgs).toHaveLength(2);
  avatarImgs[0]?.dispatchEvent(new Event('error'));
  await vi.waitFor(() =>
    expect(container.querySelectorAll('img[src="/api/uploads/avatar/stu99.png"]')).toHaveLength(0),
  );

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

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

it('locks clarification reply editor during upload/send, blocks late images, retries on upload failure, and isolates thread switches', async () => {
  const contest = makeContest({ can_manage: true, is_registered: false });
  const postedReplies: { path: string; body: { content: string } }[] = [];
  let uploadAttempt = 0;
  const upload1 = deferred<Response>();
  const upload2 = deferred<Response>();
  const reply1 = deferred<Response>();
  const reply2 = deferred<Response>();
  let replyAttempt = 0;

  const thread11 = {
    id: 11,
    contest_id: 7,
    user_id: 99,
    username: 'stu99',
    nickname: '张三',
    avatar_url: null,
    student_no: '20260099',
    problem_id: 201,
    problem_display_seq: 0,
    problem_title: '热身题',
    title: '线程十一',
    status: 0,
    admin_unread_count: 1,
    user_unread_count: 0,
    last_replied_by: 99,
    last_message_at: '2026-12-26T12:00:00Z',
    created_at: '2026-12-26T11:55:00Z',
    updated_at: '2026-12-26T12:00:00Z',
  };
  const thread12 = {
    ...thread11,
    id: 12,
    title: '线程十二',
    admin_unread_count: 0,
  };

  let blobSeq = 0;
  const createUrlSpy = vi
    .spyOn(URL, 'createObjectURL')
    .mockImplementation(() => `blob:https://oj.test/img-${++blobSeq}`);
  const revokeUrlSpy = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});

  try {
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/contests/7/problems') {
        return ok([{ problem_id: 201, display_seq: 0, title: '热身题' }]);
      }
      if (pathname === '/api/contests/7/clarifications') {
        return ok([thread11, thread12]);
      }
      if (pathname === '/api/contests/7/clarifications/11' && request.method === 'GET') {
        return ok({ thread: thread11, messages: [] });
      }
      if (pathname === '/api/contests/7/clarifications/12' && request.method === 'GET') {
        return ok({ thread: thread12, messages: [] });
      }
      if (pathname === '/api/contests/7/clarifications/images' && request.method === 'POST') {
        uploadAttempt += 1;
        return uploadAttempt === 1 ? upload1.promise : upload2.promise;
      }
      if (pathname.endsWith('/messages') && request.method === 'POST') {
        const body = (await request.json()) as { content: string };
        postedReplies.push({ path: pathname, body });
        replyAttempt += 1;
        return replyAttempt === 1 ? reply1.promise : reply2.promise;
      }
      throw new Error(`Unexpected request: ${request.method} ${pathname}`);
    });

    const { container } = await mountWithAuth(
      '/contests/7/clarifications',
      ['contest:update:all'],
      () => h(ClarificationWorkspace, { contest, mode: 'embedded' }),
    );

    await vi.waitFor(() => expect(container.textContent).toContain('线程十一'));
    await vi.waitFor(() => expect(container.textContent).toContain('Markdown 编辑器'));

    const switchBtn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
      (btn) => btn.textContent?.includes('Markdown 编辑器'),
    );
    if (!switchBtn) throw new Error('Missing Markdown switch button');
    switchBtn.click();

    const replyEditor = await vi.waitFor(() => {
      const el = container.querySelector<HTMLTextAreaElement>(
        'textarea[data-editor-id="contest-clarification-reply-md"]',
      );
      if (!el) throw new Error('Missing reply MdEditor');
      return el;
    });

    const uploadHandler = mdEditorHooks.uploadHandlers.get('contest-clarification-reply-md');
    if (!uploadHandler) throw new Error('Missing reply upload handler');

    // Stage image A and insert into reply draft
    let stagedA: string[] = [];
    uploadHandler([new File(['png-a'], 'a.png', { type: 'image/png' })], (urls) => {
      stagedA = urls;
    });
    expect(stagedA).toEqual(['blob:https://oj.test/img-1']);
    replyEditor.value = `请看附图 ![A](${stagedA[0]})`;
    replyEditor.dispatchEvent(new Event('input'));

    const sendBtn = await vi.waitFor(() => {
      const btn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find((el) =>
        el.textContent?.includes('发送回复'),
      );
      if (!btn || btn.disabled) throw new Error('Send button not enabled');
      return btn;
    });
    sendBtn.click();

    // While upload A is in-flight: editor & mode switch are locked and late image B is rejected
    await vi.waitFor(() => expect(replyEditor.disabled).toBe(true));
    expect(switchBtn.disabled).toBe(true);
    let stagedB: string[] = ['sentinel'];
    uploadHandler([new File(['png-b'], 'b.png', { type: 'image/png' })], (urls) => {
      stagedB = urls;
    });
    expect(stagedB).toEqual([]);

    // Fail upload A -> editor unlocks and preserves draft for retry
    upload1.resolve(
      Response.json({ code: 'INTERNAL_ERROR', message: 'disk busy' }, { status: 500 }),
    );
    await vi.waitFor(() => expect(replyEditor.disabled).toBe(false));
    expect(replyEditor.value).toBe('请看附图 ![A](blob:https://oj.test/img-1)');
    expect(postedReplies).toHaveLength(0);

    // Retry send: upload A succeeds, reply POST is in-flight without any blob: URL
    sendBtn.click();
    await vi.waitFor(() => expect(uploadAttempt).toBe(2));
    upload2.resolve(
      ok({
        url: '/api/uploads/contest/a.png',
        filename: 'a.png',
        content_type: 'image/png',
        size_bytes: 5,
      }),
    );
    await vi.waitFor(() => expect(postedReplies).toHaveLength(1));
    expect(postedReplies[0]?.body.content).toBe('请看附图 ![A](/api/uploads/contest/a.png)');
    expect(postedReplies[0]?.body.content).not.toContain('blob:');

    // Even if content were mutated mid-flight while message POST is pending, resolve does not wipe new text
    mdEditorHooks.setValueHandlers.get('contest-clarification-reply-md')?.('补充新文字');
    reply1.resolve(
      ok({
        id: 201,
        thread_id: 11,
        sender_id: 1,
        sender_username: 'admin',
        sender_nickname: '管理员',
        sender_avatar_url: null,
        is_from_admin: true,
        content: '请看附图 ![A](/api/uploads/contest/a.png)',
        created_at: '2026-12-26T12:05:00Z',
      }),
    );
    await vi.waitFor(() => expect(replyEditor.disabled).toBe(false));
    expect(replyEditor.value).toBe('补充新文字');

    // Start a second reply on thread 11, switch to thread 12 while in-flight, type in thread 12, then resolve old reply
    sendBtn.click();
    await vi.waitFor(() => expect(postedReplies).toHaveLength(2));
    const thread12Btn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find(
      (btn) => btn.textContent?.includes('线程十二'),
    );
    if (!thread12Btn) throw new Error('Missing thread 12 button');
    thread12Btn.click();
    const thread12Editor = await vi.waitFor(() => {
      const el = container.querySelector<HTMLTextAreaElement>(
        'textarea[data-editor-id="contest-clarification-reply-md"]',
      );
      if (!el || el.disabled || el.value !== '') throw new Error('Thread 12 editor not ready');
      return el;
    });
    thread12Editor.value = '线程十二的新草稿';
    thread12Editor.dispatchEvent(new Event('input'));

    reply2.resolve(
      ok({
        id: 202,
        thread_id: 11,
        sender_id: 1,
        sender_username: 'admin',
        sender_nickname: '管理员',
        sender_avatar_url: null,
        is_from_admin: true,
        content: '补充新文字',
        created_at: '2026-12-26T12:06:00Z',
      }),
    );
    await new Promise((r) => setTimeout(r, 20));
    expect(thread12Editor.value).toBe('线程十二的新草稿');
  } finally {
    createUrlSpy.mockRestore();
    revokeUrlSpy.mockRestore();
  }
});

it('locks participant compose dialog during delayed image upload and prevents blob URLs from being submitted', async () => {
  const contest = makeContest({ can_manage: false, is_registered: true, phase: 'running' });
  const createdThreads: { title: string; content: string }[] = [];
  const uploadDeferred = deferred<Response>();
  const createDeferred = deferred<Response>();
  let blobSeq = 0;
  const createUrlSpy = vi
    .spyOn(URL, 'createObjectURL')
    .mockImplementation(() => `blob:https://oj.test/compose-${++blobSeq}`);
  const revokeUrlSpy = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});

  try {
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/api/contests/7/problems') {
        return ok([{ problem_id: 201, display_seq: 0, title: '热身题' }]);
      }
      if (pathname === '/api/contests/7/clarifications' && request.method === 'GET') {
        return ok([]);
      }
      if (pathname === '/api/contests/7/clarifications/images' && request.method === 'POST') {
        return uploadDeferred.promise;
      }
      if (pathname === '/api/contests/7/clarifications' && request.method === 'POST') {
        const body = (await request.json()) as { title: string; content: string };
        createdThreads.push(body);
        return createDeferred.promise;
      }
      if (pathname === '/api/contests/7/clarifications/55' && request.method === 'GET') {
        return ok({
          thread: {
            id: 55,
            contest_id: 7,
            user_id: 1,
            username: 'admin',
            nickname: '参赛者',
            avatar_url: null,
            student_no: null,
            problem_id: null,
            problem_display_seq: null,
            problem_title: null,
            title: '样例疑问',
            status: 0,
            admin_unread_count: 1,
            user_unread_count: 0,
            last_replied_by: 1,
            last_message_at: '2026-12-26T12:10:00Z',
            created_at: '2026-12-26T12:10:00Z',
            updated_at: '2026-12-26T12:10:00Z',
          },
          messages: [],
        });
      }
      throw new Error(`Unexpected request: ${request.method} ${pathname}`);
    });

    const { container } = await mountWithAuth('/contests/7/clarifications', [], () =>
      h(ClarificationWorkspace, { contest, mode: 'embedded' }),
    );

    const openBtn = await vi.waitFor(() => {
      const btn = Array.from(container.querySelectorAll<HTMLButtonElement>('button')).find((el) =>
        el.textContent?.includes('发起提问'),
      );
      if (!btn) throw new Error('Missing open compose button');
      return btn;
    });
    openBtn.click();

    const titleInput = await vi.waitFor(() => {
      const el = document.querySelector<HTMLInputElement>('#clarification-title');
      if (!el) throw new Error('Missing compose title input');
      return el;
    });
    const composeEditor = await vi.waitFor(() => {
      const el = document.querySelector<HTMLTextAreaElement>(
        'textarea[data-editor-id="contest-clarification-compose"]',
      );
      if (!el) throw new Error('Missing compose MdEditor');
      return el;
    });
    const uploadHandler = mdEditorHooks.uploadHandlers.get('contest-clarification-compose');
    if (!uploadHandler) throw new Error('Missing compose upload handler');

    titleInput.value = '样例疑问';
    titleInput.dispatchEvent(new Event('input'));

    let stagedA: string[] = [];
    uploadHandler([new File(['png-a'], 'a.png', { type: 'image/png' })], (urls) => {
      stagedA = urls;
    });
    composeEditor.value = `截图 ![A](${stagedA[0]})`;
    composeEditor.dispatchEvent(new Event('input'));

    const submitBtn = await vi.waitFor(() => {
      const btn = Array.from(document.querySelectorAll<HTMLButtonElement>('button')).find((el) =>
        el.textContent?.includes('提交问题'),
      );
      if (!btn || btn.disabled) throw new Error('Submit button not enabled');
      return btn;
    });
    submitBtn.click();

    // While upload A is pending: title and editor locked, staging B rejected
    await vi.waitFor(() => expect(composeEditor.disabled).toBe(true));
    expect(titleInput.disabled).toBe(true);
    let stagedB: string[] = ['sentinel'];
    uploadHandler([new File(['png-b'], 'b.png', { type: 'image/png' })], (urls) => {
      stagedB = urls;
    });
    expect(stagedB).toEqual([]);

    uploadDeferred.resolve(
      ok({
        url: '/api/uploads/contest/compose-a.png',
        filename: 'compose-a.png',
        content_type: 'image/png',
        size_bytes: 5,
      }),
    );

    await vi.waitFor(() => expect(createdThreads).toHaveLength(1));
    expect(createdThreads[0]).toEqual({
      title: '样例疑问',
      content: '截图 ![A](/api/uploads/contest/compose-a.png)',
    });
    expect(createdThreads[0]?.content).not.toContain('blob:');

    createDeferred.resolve(
      ok({
        thread: {
          id: 55,
          contest_id: 7,
          user_id: 1,
          username: 'admin',
          nickname: '参赛者',
          avatar_url: null,
          student_no: null,
          problem_id: null,
          problem_display_seq: null,
          problem_title: null,
          title: '样例疑问',
          status: 0,
          admin_unread_count: 1,
          user_unread_count: 0,
          last_replied_by: 1,
          last_message_at: '2026-12-26T12:10:00Z',
          created_at: '2026-12-26T12:10:00Z',
          updated_at: '2026-12-26T12:10:00Z',
        },
        messages: [],
      }),
    );
    await vi.waitFor(() => expect(document.querySelector('#clarification-title')).toBeNull());
  } finally {
    createUrlSpy.mockRestore();
    revokeUrlSpy.mockRestore();
  }
});
