import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, reactive, ref, type App } from 'vue';
import { createMemoryHistory, createRouter, RouterView } from 'vue-router';
import ConfirmationService from 'primevue/confirmationservice';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import type { ToastMessageOptions } from 'primevue/toast';
import { createApiClient } from '@/api/client';
import { createRheniumApp } from '@/app/createApp';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession, type AuthApi } from '@/features/auth/session';
import type { ClarificationThread, Contest, ContestAnnouncement } from '@/features/contests/api';
import {
  CONTEST_ALERT_FOREGROUND_MIN_GAP_MS,
  CONTEST_ALERT_POLL_MS,
  contestAlertStorageKey,
  createContestAlertsController,
  type ContestAlertLockRunner,
  type ContestAlertStorage,
  type ContestAlertsController,
} from '@/features/contests/alerts';
import {
  buildClarificationToast,
  createAlertStorageAdapter,
  createToastSlotManager,
} from '@/features/contests/alertState';
import { isContestContentOpen } from '@/features/contests/contest';
import HomeworkDetail from '@/themes/classic/pages/contests/homeworkDetail.vue';

vi.mock('md-editor-v3', () => ({
  MdEditor: {
    props: ['id', 'modelValue', 'disabled'],
    emits: ['update:modelValue', 'onUploadImg'],
    template:
      '<textarea data-testid="md-editor" :disabled="disabled" :value="modelValue" @input="$emit(\'update:modelValue\', $event.target.value)" />',
  },
  MdPreview: {
    props: ['modelValue'],
    template: '<div class="md-preview">{{ modelValue }}</div>',
  },
  config: vi.fn(),
}));

vi.mock('@/themes/classic/pages/problems/ProblemSubmission.vue', () => ({
  default: { render: () => null },
}));

const fetchMock = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

let visibilityState: DocumentVisibilityState = 'visible';
Object.defineProperty(document, 'visibilityState', {
  configurable: true,
  get: () => visibilityState,
});

function setVisibility(state: DocumentVisibilityState) {
  visibilityState = state;
  document.dispatchEvent(new Event('visibilitychange'));
}

const cleanups: (() => void)[] = [];

afterEach(() => {
  while (cleanups.length > 0) cleanups.pop()?.();
  visibilityState = 'visible';
  window.localStorage.clear();
  fetchMock.mockReset();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

afterAll(() => vi.unstubAllGlobals());

function ok(data: unknown) {
  return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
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
    can_edit_core: false,
    can_manage: false,
    can_join: false,
    is_registered: true,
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

function makeAnnouncement(
  id: number,
  overrides: Partial<ContestAnnouncement> = {},
): ContestAnnouncement {
  return {
    id,
    contest_id: 7,
    author_id: 1,
    title: `公告 ${id}`,
    content: `公告正文 ${id}`,
    created_at: `2026-12-26T12:0${id}:00Z`,
    updated_at: `2026-12-26T12:0${id}:00Z`,
    ...overrides,
  };
}

function makeThread(id: number, overrides: Partial<ClarificationThread> = {}): ClarificationThread {
  return {
    id,
    contest_id: 7,
    user_id: 2,
    username: 'stu2',
    nickname: '学生乙',
    avatar_url: null,
    student_no: '20260002',
    problem_id: 201,
    problem_display_seq: 0,
    problem_title: '热身题',
    title: `问题 ${id}`,
    status: 1,
    admin_unread_count: 0,
    user_unread_count: 1,
    last_replied_by: 1,
    last_message_at: '2026-12-26T12:01:00Z',
    created_at: '2026-12-26T12:00:00Z',
    updated_at: '2026-12-26T12:01:00Z',
    ...overrides,
  };
}

function createSharedLockRunner(): ContestAlertLockRunner {
  const queues = new Map<string, Promise<unknown>>();
  return async <T>(name: string, task: () => T | Promise<T>) => {
    const prev = queues.get(name) ?? Promise.resolve();
    const next = prev.then(task, task);
    const tail = next.then(
      () => undefined,
      () => undefined,
    );
    queues.set(name, tail);
    void tail.finally(() => {
      if (queues.get(name) === tail) queues.delete(name);
    });
    return next;
  };
}

function makeToastStub() {
  const active: ToastMessageOptions[] = [];
  const added: ToastMessageOptions[] = [];
  const removed: ToastMessageOptions[] = [];
  const toast = {
    add: vi.fn((msg: ToastMessageOptions) => {
      added.push(msg);
      active.push(msg);
    }),
    remove: vi.fn((msg: ToastMessageOptions) => {
      removed.push(msg);
      const idx = active.indexOf(msg);
      if (idx >= 0) active.splice(idx, 1);
    }),
    removeGroup: vi.fn(),
    removeAllGroups: vi.fn(),
  };
  return { toast, active, added, removed };
}

function readStored(userId: number, contestId: number): ContestAlertStorage {
  const raw = window.localStorage.getItem(contestAlertStorageKey(userId, contestId));
  return raw
    ? (JSON.parse(raw) as ContestAlertStorage)
    : {
        readAnnouncementIds: [],
        alertedAnnouncementIds: [],
        alertedClarifications: {},
        clarificationRevision: 0,
      };
}

function dispatchStorageChange(key: string) {
  window.dispatchEvent(new StorageEvent('storage', { key }));
}

async function flushAsync(turns = 8) {
  for (let i = 0; i < turns; i += 1) {
    await Promise.resolve();
  }
}

async function createStandaloneController(params: {
  userId?: number;
  contest: Contest;
  openContent?: boolean;
  path?: string;
  requestLock?: ContestAlertLockRunner;
  isHidden?: () => boolean;
  viewingAnnouncements?: boolean;
  activeThreadId?: number;
  fetchImpl?: (request: Request) => Promise<Response>;
}) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/contests', name: 'Contests', component: { render: () => null } },
      { path: '/contests/:contestId', name: 'Contest', component: { render: () => null } },
      {
        path: '/contests/:contestId/problems',
        name: 'ContestProblems',
        component: { render: () => null },
      },
      {
        path: '/contests/:contestId/problems/:seq',
        name: 'ContestProblem',
        component: { render: () => null },
      },
      {
        path: '/contests/:contestId/announcements',
        name: 'ContestAnnouncements',
        component: { render: () => null },
      },
      {
        path: '/contests/:contestId/clarifications',
        name: 'Clarifications',
        component: { render: () => null },
      },
      {
        path: '/contests/:contestId/clarifications/:threadId',
        name: 'Clarification',
        component: { render: () => null },
      },
    ],
  });
  await router.push(params.path ?? `/contests/${params.contest.id}/problems`);
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: params.userId ?? 2,
    username: `user${params.userId ?? 2}`,
    nickname: `用户${params.userId ?? 2}`,
    password_initialized: true,
    roles: [],
    perms: params.contest.can_manage ? ['contest:update:all'] : [],
  };
  const contestRef = ref<Contest | undefined>(params.contest);
  const openRef = ref(params.openContent ?? isContestContentOpen(params.contest));
  const viewingAnnRef = ref(params.viewingAnnouncements ?? false);
  const activeThreadRef = ref<number | undefined>(params.activeThreadId);
  const client = createApiClient({
    fetch: params.fetchImpl ?? ((req) => fetchMock(req)),
  });
  const toastStub = makeToastStub();
  const controller: ContestAlertsController = createContestAlertsController({
    auth,
    client,
    router,
    toast: toastStub.toast as unknown as ReturnType<typeof import('primevue/usetoast').useToast>,
    toastGroup: 'test-app',
    requestLock: params.requestLock,
    isHidden: params.isHidden,
  });
  const unbind = controller.bindSource({
    contest: () => contestRef.value,
    openContent: () => openRef.value,
    viewingAnnouncements: () => viewingAnnRef.value,
    activeClarificationThreadId: () => activeThreadRef.value,
  });
  cleanups.push(() => {
    unbind();
    controller.dispose();
  });
  return {
    controller,
    auth,
    router,
    toastStub,
    contestRef,
    openRef,
    viewingAnnRef,
    activeThreadRef,
  };
}

async function mountFullApp(params: { userId: number; perms?: string[]; path: string }) {
  const user = {
    id: params.userId,
    username: `user${params.userId}`,
    nickname: `用户${params.userId}`,
    password_initialized: true,
    roles: [],
    perms: params.perms ?? [],
    profile: {},
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    stats: { ac_count: 0, solved_count: 0, submission_count: 0 },
  };
  const api: AuthApi = {
    getCurrentUser: vi.fn(async () => user),
    login: vi.fn(),
    register: vi.fn(),
    logout: vi.fn(async () => undefined),
    firstPassword: vi.fn(),
    changePassword: vi.fn(),
  };
  const mounted = createRheniumApp(createMemoryHistory(), api);
  await mounted.auth.initialize(true);
  await mounted.router.push(params.path);
  await mounted.router.isReady();
  const root = document.createElement('div');
  document.body.append(root);
  mounted.app.mount(root);
  cleanups.push(() => {
    mounted.app.unmount();
    root.remove();
  });
  return { ...mounted, root };
}

it('deduplicates concurrent dual-controller claims via Web Locks and preserves concurrent announcement-read + clarification writes', async () => {
  const lock = createSharedLockRunner();
  const annA = deferred<Response>();
  const annB = deferred<Response>();
  const clarA = deferred<Response>();
  const clarB = deferred<Response>();

  const a = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return annA.promise;
      return clarA.promise;
    },
  });
  const b = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return annB.promise;
      return clarB.promise;
    },
  });

  // Concurrently resolve identical poll responses in both visible tabs
  const announcement = makeAnnouncement(10, { title: '并发公告' });
  const thread = makeThread(11, { user_unread_count: 1, last_message_at: '2026-12-26T12:01:00Z' });
  annA.resolve(ok([announcement]));
  annB.resolve(ok([announcement]));
  clarA.resolve(ok([thread]));
  clarB.resolve(ok([thread]));

  await vi.waitFor(() => {
    expect(a.controller.unreadAnnouncements.value).toBe(1);
    expect(b.controller.unreadAnnouncements.value).toBe(1);
  });
  await flushAsync(12);

  // Total bottom-right announcement toasts across both tabs MUST be 1
  const annToasts = [...a.toastStub.added, ...b.toastStub.added].filter(
    (m) => (m.data as { kind?: string })?.kind === 'contest-announcement',
  );
  const clarToasts = [...a.toastStub.added, ...b.toastStub.added].filter(
    (m) => (m.data as { kind?: string })?.kind === 'contest-clarification',
  );
  expect(annToasts).toHaveLength(1);
  expect(clarToasts).toHaveLength(1);

  // Concurrent announcement markRead in A + newer clarification watermark in B preserve BOTH fields
  const thread2 = makeThread(12, { user_unread_count: 1, last_message_at: '2026-12-26T12:05:00Z' });
  const bRefresh = createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return ok([announcement]);
      return ok([thread, thread2]);
    },
  });
  const syncPromise = a.controller.syncAnnouncements(7, [announcement], { viewingPage: true });
  const cInstance = await bRefresh;
  await Promise.all([syncPromise, flushAsync(12)]);
  await vi.waitFor(() => {
    const stored = readStored(2, 7);
    expect(stored.readAnnouncementIds).toContain(10);
    expect(stored.alertedClarifications['12']).toBe('user:1:2026-12-26T12:05:00Z');
  });
  expect(cInstance.controller.unreadClarifications.value).toBe(2);
});

it('guards cross-tab out-of-order clarification commits via shared clarificationRevision (W1 after W2, zero after W2, stale unread after read with/without prior watermark)', async () => {
  const lock = createSharedLockRunner();
  const w1 = makeThread(11, { user_unread_count: 1, last_message_at: '2026-12-26T12:01:00Z' });
  const w2 = makeThread(11, { user_unread_count: 2, last_message_at: '2026-12-26T12:02:00Z' });
  const w3 = makeThread(11, { user_unread_count: 3, last_message_at: '2026-12-26T12:03:00Z' });

  // Case 1: Stale W1 settles in A after B committed W2 (before storage event reaches A)
  let serverThreads: ClarificationThread[] = [w2];
  const aFirstClar = deferred<Response>();
  let aClarCalls = 0;
  let bClarCalls = 0;

  const a = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return ok([]);
      aClarCalls += 1;
      if (aClarCalls === 1) return aFirstClar.promise;
      return ok(serverThreads);
    },
  });
  const b = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return ok([]);
      bClarCalls += 1;
      return ok(serverThreads);
    },
  });

  await vi.waitFor(() => {
    expect(readStored(2, 7).alertedClarifications['11']).toBe('user:2:2026-12-26T12:02:00Z');
  });
  const revAfterW2 = readStored(2, 7).clarificationRevision;
  expect(revAfterW2).toBe(1);
  expect(b.toastStub.added).toHaveLength(1);

  // Release stale W1 in A before any storage event arrives -> MUST NOT regress to W1 or pop toast for W1
  aFirstClar.resolve(ok([w1]));
  await vi.waitFor(() => expect(aClarCalls).toBe(2));
  await flushAsync(10);
  expect(readStored(2, 7).alertedClarifications['11']).toBe('user:2:2026-12-26T12:02:00Z');
  expect(readStored(2, 7).clarificationRevision).toBe(revAfterW2);
  expect(a.toastStub.added).toHaveLength(0);
  expect(a.controller.unreadClarifications.value).toBe(2);

  // Steady-state unchanged poll does NOT bump revision or re-alert W2
  await a.controller.refreshClarifications();
  await b.controller.refreshClarifications();
  await flushAsync(8);
  expect(readStored(2, 7).clarificationRevision).toBe(revAfterW2);
  expect(a.toastStub.added).toHaveLength(0);
  expect(b.toastStub.added).toHaveLength(1);

  // Genuinely newer W3 STILL alerts
  serverThreads = [w3];
  await b.controller.refreshClarifications();
  await flushAsync(8);
  expect(readStored(2, 7).alertedClarifications['11']).toBe('user:3:2026-12-26T12:03:00Z');
  expect(b.toastStub.added).toHaveLength(2);
  expect(bClarCalls).toBeGreaterThanOrEqual(3);

  // Case 2: Stale zero-unread settles in A after B committed W2 on contest 8
  const staleZeroA = deferred<Response>();
  let a8Calls = 0;
  let server8: ClarificationThread[] = [
    makeThread(21, {
      contest_id: 8,
      user_unread_count: 2,
      last_message_at: '2026-12-26T12:02:00Z',
    }),
  ];
  const a8 = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 8 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return ok([]);
      a8Calls += 1;
      if (a8Calls === 1) return staleZeroA.promise;
      return ok(server8);
    },
  });
  const b8 = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 8 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return ok([]);
      return ok(server8);
    },
  });
  await vi.waitFor(() =>
    expect(readStored(2, 8).alertedClarifications['21']).toBe('user:2:2026-12-26T12:02:00Z'),
  );
  staleZeroA.resolve(ok([]));
  await vi.waitFor(() => expect(a8Calls).toBe(2));
  await flushAsync(10);
  expect(readStored(2, 8).alertedClarifications['21']).toBe('user:2:2026-12-26T12:02:00Z');
  expect(a8.controller.unreadClarifications.value).toBe(2);
  expect(a8.toastStub.added).toHaveLength(0);
  expect(b8.toastStub.added).toHaveLength(1);

  // Case 3a & 3b: Stale unread settles in A after B confirmed read (WITHOUT prior watermark AND WITH prior watermark)
  for (const [contestId, seedWatermark] of [
    [9, false],
    [10, true],
  ] as const) {
    if (seedWatermark) {
      window.localStorage.setItem(
        contestAlertStorageKey(2, contestId),
        JSON.stringify({
          readAnnouncementIds: [],
          alertedAnnouncementIds: [],
          alertedClarifications: { '31': 'user:1:2026-12-26T12:01:00Z' },
          clarificationRevision: 1,
        }),
      );
    }
    const staleUnreadA = deferred<Response>();
    let aCalls = 0;
    let serverRows: ClarificationThread[] = [];
    const ca = await createStandaloneController({
      userId: 2,
      contest: makeContest({ id: contestId }),
      requestLock: lock,
      fetchImpl: async (req) => {
        const path = new URL(req.url, 'http://localhost').pathname;
        if (path.endsWith('/announcements')) return ok([]);
        aCalls += 1;
        if (aCalls === 1) return staleUnreadA.promise;
        return ok(serverRows);
      },
    });
    const cb = await createStandaloneController({
      userId: 2,
      contest: makeContest({ id: contestId }),
      requestLock: lock,
      fetchImpl: async (req) => {
        const path = new URL(req.url, 'http://localhost').pathname;
        if (path.endsWith('/announcements')) return ok([]);
        return ok(serverRows);
      },
    });
    await flushAsync(8);
    // B confirms reading thread 31 on server (now serverRows has 0 unread)
    serverRows = [makeThread(31, { contest_id: contestId, user_unread_count: 0 })];
    await cb.controller.notifyClarificationActivity();
    await flushAsync(8);

    // A's pre-read unread snapshot resolves late (before storage event) -> MUST NOT resurrect
    staleUnreadA.resolve(ok([makeThread(31, { contest_id: contestId, user_unread_count: 1 })]));
    await vi.waitFor(() => expect(aCalls).toBe(2));
    await flushAsync(10);
    expect(ca.controller.unreadClarifications.value).toBe(0);
    expect(ca.toastStub.added).toHaveLength(0);
    expect(readStored(2, contestId).alertedClarifications).toEqual({});
  }
});

it('handles equal-count clarification replacement across tabs via per-key storage diffing and retargets stale open toast', async () => {
  const lock = createSharedLockRunner();
  const t11 = makeThread(11, {
    title: '旧问题11',
    user_unread_count: 1,
    last_message_at: '2026-12-26T12:01:00Z',
  });
  const t12 = makeThread(12, {
    title: '新问题12',
    user_unread_count: 1,
    last_message_at: '2026-12-26T12:05:00Z',
  });
  let serverRows: ClarificationThread[] = [t11];

  const a = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return ok([]);
      return ok(serverRows);
    },
  });
  await vi.waitFor(() => expect(a.toastStub.active).toHaveLength(1));
  expect((a.toastStub.active[0]?.data as { target?: unknown })?.target).toEqual({
    name: 'Clarification',
    params: { contestId: 7, threadId: 11 },
  });

  // Tab B reads thread 11 while thread 12 simultaneously becomes unread (map size remains 1!)
  serverRows = [t12];
  const prevRev = readStored(2, 7).clarificationRevision;
  window.localStorage.setItem(
    contestAlertStorageKey(2, 7),
    JSON.stringify({
      readAnnouncementIds: [],
      alertedAnnouncementIds: [],
      alertedClarifications: { '12': 'user:1:2026-12-26T12:05:00Z' },
      clarificationRevision: prevRev, // even if only the key changed with equal count
    }),
  );
  dispatchStorageChange(contestAlertStorageKey(2, 7));

  await vi.waitFor(() => {
    expect(a.toastStub.active).toHaveLength(1);
    expect((a.toastStub.active[0]?.data as { target?: unknown })?.target).toEqual({
      name: 'Clarification',
      params: { contestId: 7, threadId: 12 },
    });
  });
  expect(a.toastStub.active[0]?.detail).toContain('新问题12');
});

it('pauses hidden clarification detail and announcement tabs across two tabs, suppresses hidden-settling claims, and resumes cleanly', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-26T12:00:00Z') });
  const lock = createSharedLockRunner();
  const contest = makeContest({ id: 7, can_manage: false, is_registered: true });
  let serverThread = makeThread(11, {
    user_unread_count: 0,
    last_message_at: '2026-12-26T12:00:00Z',
  });
  let serverMessages = [
    {
      id: 101,
      thread_id: 11,
      sender_id: 2,
      sender_username: 'stu2',
      sender_nickname: '学生乙',
      sender_avatar_url: null,
      is_from_admin: false,
      content: '请问数据范围？',
      created_at: '2026-12-26T12:00:00Z',
    },
  ];
  let detailGets = 0;

  fetchMock.mockImplementation(async (req) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    if (path === '/api/contests/7') return ok(contest);
    if (path === '/api/contests/7/problems')
      return ok([{ problem_id: 201, display_seq: 0, title: '热身题' }]);
    if (path === '/api/contests/7/announcements') return ok([]);
    if (path === '/api/contests/7/clarifications') return ok([serverThread]);
    if (path === '/api/contests/7/clarifications/11') {
      detailGets += 1;
      // Backend GET detail clears user_unread_count on read
      serverThread = { ...serverThread, user_unread_count: 0 };
      return ok({ thread: serverThread, messages: serverMessages });
    }
    throw new Error(`Unexpected ${req.method} ${path}`);
  });

  // Tab A mounted on clarification detail /contests/7/clarifications/11
  const routerA = createRouter({
    history: createMemoryHistory(),
    routes: [
      {
        path: '/contests/:contestId',
        name: 'Contest',
        component: HomeworkDetail,
        meta: { pageId: 'Contest' },
      },
      {
        path: '/contests/:contestId/problems',
        name: 'ContestProblems',
        component: HomeworkDetail,
        meta: { pageId: 'ContestProblems' },
      },
      {
        path: '/contests/:contestId/rank',
        name: 'ContestRank',
        component: HomeworkDetail,
        meta: { pageId: 'ContestRank' },
      },
      {
        path: '/contests/:contestId/submissions',
        name: 'ContestSubmissions',
        component: HomeworkDetail,
        meta: { pageId: 'ContestSubmissions' },
      },
      {
        path: '/contests/:contestId/announcements',
        name: 'ContestAnnouncements',
        component: HomeworkDetail,
        meta: { pageId: 'ContestAnnouncements' },
      },
      {
        path: '/contests/:contestId/clarifications',
        name: 'Clarifications',
        component: HomeworkDetail,
        meta: { pageId: 'Clarifications' },
      },
      {
        path: '/contests/:contestId/clarifications/:threadId',
        name: 'Clarification',
        component: HomeworkDetail,
        meta: { pageId: 'Clarification' },
      },
    ],
  });
  await routerA.push('/contests/7/clarifications/11');
  const authA = createAuthSession(authApi);
  authA.state.status = 'authenticated';
  authA.state.user = {
    id: 2,
    username: 'stu2',
    nickname: '学生乙',
    password_initialized: true,
    roles: [],
    perms: [],
  };
  const rootA = document.createElement('div');
  document.body.append(rootA);
  const appA: App = createApp({
    render: () => [h(Toast, { position: 'bottom-right' }), h(RouterView)],
  })
    .use(routerA)
    .use(PrimeVue)
    .use(ToastService)
    .use(ConfirmationService)
    .provide(authSessionKey, authA);
  appA.mount(rootA);
  cleanups.push(() => {
    appA.unmount();
    rootA.remove();
  });

  await vi.waitFor(() => expect(detailGets).toBe(1));

  // Hide Tab A, then admin posts a reply on shared server
  setVisibility('hidden');
  serverThread = { ...serverThread, user_unread_count: 1, last_message_at: '2026-12-26T12:00:35Z' };
  serverMessages = [
    ...serverMessages,
    {
      id: 102,
      thread_id: 11,
      sender_id: 1,
      sender_username: 'admin',
      sender_nickname: '管理员',
      sender_avatar_url: null,
      is_from_admin: true,
      content: 'n <= 10^5',
      created_at: '2026-12-26T12:00:35Z',
    },
  ];

  // Advance > 30s while Tab A is hidden -> Tab A sends ZERO new detail GETs, while visible Tab B alerts normally!
  const tabB = await createStandaloneController({
    userId: 2,
    contest,
    path: '/contests/7/problems/0',
    requestLock: lock,
    isHidden: () => false,
  });
  await vi.advanceTimersByTimeAsync(35_000);
  expect(detailGets).toBe(1);
  expect(serverThread.user_unread_count).toBe(1);
  await vi.waitFor(() => {
    expect(tabB.controller.unreadClarifications.value).toBe(1);
    expect(tabB.toastStub.active).toHaveLength(1);
  });

  // Tab A returns visible -> reads detail (clearing server unread) and bumps shared storage -> Tab B clears!
  setVisibility('visible');
  await vi.waitFor(() => expect(detailGets).toBe(2));
  expect(serverThread.user_unread_count).toBe(0);
  dispatchStorageChange(contestAlertStorageKey(2, 7));
  await vi.waitFor(() => {
    expect(tabB.controller.unreadClarifications.value).toBe(0);
    expect(tabB.toastStub.active).toHaveLength(0);
  });
  tabB.controller.dispose();

  // Announcements page hidden: new announcement arrives -> ZERO new GETs & ZERO read marks while hidden; returning visible marks read
  let serverAnnouncements: ContestAnnouncement[] = [makeAnnouncement(1, { title: '初始公告' })];
  let annGets = 0;
  fetchMock.mockImplementation(async (req) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    if (path === '/api/contests/7') return ok(contest);
    if (path === '/api/contests/7/announcements') {
      annGets += 1;
      return ok(serverAnnouncements);
    }
    if (path === '/api/contests/7/clarifications') return ok([]);
    if (path.startsWith('/api/users/')) return ok({ id: 1, nickname: '管理员' });
    throw new Error(`Unexpected ${req.method} ${path}`);
  });
  await routerA.push('/contests/7/announcements');
  await vi.waitFor(() => expect(annGets).toBe(1));
  await vi.waitFor(() => expect(readStored(2, 7).readAnnouncementIds).toContain(1));

  setVisibility('hidden');
  serverAnnouncements = [makeAnnouncement(2, { title: '隐藏期间新公告' }), ...serverAnnouncements];
  await vi.advanceTimersByTimeAsync(20_000);
  expect(annGets).toBe(1);
  expect(readStored(2, 7).readAnnouncementIds).not.toContain(2);

  setVisibility('visible');
  await vi.waitFor(() => expect(annGets).toBe(2));
  await vi.waitFor(() => expect(readStored(2, 7).readAnnouncementIds).toContain(2));

  // Verify hidden-settling response in controller writes ZERO storage & ZERO toast
  const hiddenDeferred = deferred<Response>();
  const hiddenCtrl = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 12 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) return hiddenDeferred.promise;
      return ok([]);
    },
  });
  setVisibility('hidden');
  hiddenDeferred.resolve(ok([makeAnnouncement(88, { contest_id: 12, title: '隐藏期间到达' })]));
  await flushAsync(10);
  expect(hiddenCtrl.toastStub.added).toHaveLength(0);
  expect(readStored(2, 12).alertedAnnouncementIds).toEqual([]);

  // Rapid visibility flicker (< 3s) does not burst-poll; returning after >= 3s refreshes
  let flickerAnnCalls = 0;
  const flickerCtrl = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 13 }),
    requestLock: lock,
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) {
        flickerAnnCalls += 1;
        return ok([]);
      }
      return ok([]);
    },
  });
  setVisibility('visible');
  await vi.waitFor(() => expect(flickerAnnCalls).toBe(1));
  await vi.advanceTimersByTimeAsync(CONTEST_ALERT_FOREGROUND_MIN_GAP_MS - 1000);
  setVisibility('hidden');
  setVisibility('visible');
  await flushAsync(6);
  expect(flickerAnnCalls).toBe(1);
  await vi.advanceTimersByTimeAsync(CONTEST_ALERT_FOREGROUND_MIN_GAP_MS);
  setVisibility('hidden');
  setVisibility('visible');
  await vi.waitFor(() => expect(flickerAnnCalls).toBe(2));
  expect(flickerCtrl.controller.unreadAnnouncements.value).toBe(0);
});

it('handles storage unavailable/corrupt fallback, silent 5xx retries, and 403 per-resource stop', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-26T12:00:00Z') });
  window.localStorage.setItem(contestAlertStorageKey(2, 7), '{corrupt-json');

  let annCalls = 0;
  let clarCalls = 0;
  const ctrl = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      if (path.endsWith('/announcements')) {
        annCalls += 1;
        if (annCalls === 1) {
          return Response.json({ code: 'INTERNAL_ERROR', message: 'db busy' }, { status: 500 });
        }
        return ok([makeAnnouncement(50, { title: '恢复后的公告' })]);
      }
      clarCalls += 1;
      return Response.json({ code: 'CONTEST_ACCESS_DENIED', message: 'denied' }, { status: 403 });
    },
  });

  await vi.waitFor(() => {
    expect(annCalls).toBe(1);
    expect(clarCalls).toBe(1);
  });
  // Transient 500 stays silent (zero error toast)
  expect(ctrl.toastStub.added).toHaveLength(0);

  // Storage write failure falls back to in-memory deduplication without throwing
  const setItemSpy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new DOMException('Quota exceeded', 'QuotaExceededError');
  });
  const getItemSpy = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
    throw new DOMException('Denied', 'SecurityError');
  });

  await vi.advanceTimersByTimeAsync(CONTEST_ALERT_POLL_MS);
  await vi.waitFor(() => expect(annCalls).toBe(2));
  expect(clarCalls).toBe(1); // 403 stopped clarification polling permanently for this context
  expect(ctrl.toastStub.added).toHaveLength(1);
  expect(ctrl.controller.unreadAnnouncements.value).toBe(1);

  // Next 30s tick: still deduplicated via in-memory fallback, zero duplicate toast
  await vi.advanceTimersByTimeAsync(CONTEST_ALERT_POLL_MS);
  await vi.waitFor(() => expect(annCalls).toBe(3));
  expect(ctrl.toastStub.added).toHaveLength(1);
  setItemSpy.mockRestore();
  getItemSpy.mockRestore();
});

it('enforces upcoming non-staff and unenrolled ended-public eligibility gates', async () => {
  const requests: string[] = [];
  const upcomingContest = makeContest({
    id: 7,
    phase: 'upcoming',
    can_manage: false,
    is_registered: true,
  });
  const c1 = await createStandaloneController({
    userId: 2,
    contest: upcomingContest,
    fetchImpl: async (req) => {
      requests.push(new URL(req.url, 'http://localhost').pathname);
      return ok([]);
    },
  });
  await flushAsync(8);
  expect(requests).toEqual([]);

  // Transition upcoming -> running opens content and starts polling
  c1.contestRef.value = makeContest({
    id: 7,
    phase: 'running',
    can_manage: false,
    is_registered: true,
  });
  c1.openRef.value = true;
  await vi.waitFor(() =>
    expect(requests).toEqual(['/api/contests/7/announcements', '/api/contests/7/clarifications']),
  );

  // Unenrolled ended public visitor: polls announcements ONLY, ZERO clarification requests
  requests.length = 0;
  const endedPublic = makeContest({
    id: 8,
    phase: 'ended',
    access_mode: 'public',
    can_manage: false,
    is_registered: false,
  });
  await createStandaloneController({
    userId: 3,
    contest: endedPublic,
    fetchImpl: async (req) => {
      requests.push(new URL(req.url, 'http://localhost').pathname);
      return ok([]);
    },
  });
  await vi.waitFor(() => expect(requests).toEqual(['/api/contests/8/announcements']));
});

it('delivers full-app participant & manager alerts, tab badges, click navigation, detail-before-list & filtered-list read clearing, stale snapshot rejection, shared-PC isolation, in-contest survival, and exit cleanup', async () => {
  const contest7 = makeContest({ id: 7, can_manage: false, is_registered: true });
  const contest8 = makeContest({ id: 8, can_manage: false, is_registered: true });
  let announcements7: ContestAnnouncement[] = [makeAnnouncement(1, { title: 'A题数据更正' })];
  let threads7: ClarificationThread[] = [
    makeThread(11, {
      title: '样例疑问',
      user_unread_count: 1,
      last_message_at: '2026-12-26T12:01:00Z',
    }),
  ];
  let holdClarList: ReturnType<typeof deferred<Response>> | undefined;
  let holdBgAnn: ReturnType<typeof deferred<Response>> | undefined;
  let detailCalls = 0;

  fetchMock.mockImplementation(async (req) => {
    const url = new URL(req.url, 'http://localhost');
    const path = url.pathname;
    if (path === '/api/site/public') return ok({ site_name: 'Rhenium' });
    if (path === '/api/contests/7') return ok(contest7);
    if (path === '/api/contests/8') return ok(contest8);
    if (path === '/api/contests/7/problems' || path === '/api/contests/8/problems') {
      return ok([
        {
          problem_id: 201,
          display_seq: 0,
          title: '热身题',
          time_limit_ms: 1000,
          memory_limit_mb: 128,
          stack_limit_mb: 64,
          submission_count: 1,
          ac_count: 1,
          progress: 'accepted',
        },
      ]);
    }
    if (path === '/api/contests/7/problems/statistics') return ok([]);
    if (path === '/api/contests/7/problems/0') {
      return ok({
        problem_id: 201,
        display_seq: 0,
        title: '热身题',
        time_limit_ms: 1000,
        memory_limit_mb: 128,
        stack_limit_mb: 64,
        submission_count: 1,
        ac_count: 1,
        progress: 'accepted',
        creator_username: 'admin',
        creator_nickname: '管理员',
        judge_mode: 'default',
        examples: [],
        languages: [],
      });
    }
    if (path === '/api/contests/7/announcements') {
      if (holdBgAnn) {
        const pending = holdBgAnn;
        holdBgAnn = undefined;
        return pending.promise;
      }
      return ok(announcements7);
    }
    if (path === '/api/contests/8/announcements') return ok([]);
    if (path === '/api/contests/7/clarifications') {
      if (holdClarList) {
        const pending = holdClarList;
        holdClarList = undefined;
        return pending.promise;
      }
      if (url.searchParams.get('status') === '2') return ok([]);
      return ok(threads7);
    }
    if (path === '/api/contests/8/clarifications') return ok([]);
    if (path === '/api/contests/7/clarifications/11') {
      detailCalls += 1;
      threads7 = threads7.map((t) => (t.id === 11 ? { ...t, user_unread_count: 0 } : t));
      return ok({
        thread: threads7[0],
        messages: [
          {
            id: 501,
            thread_id: 11,
            sender_id: 1,
            sender_username: 'admin',
            sender_nickname: '管理员',
            sender_avatar_url: null,
            is_from_admin: true,
            content: '请以新样例为准',
            created_at: '2026-12-26T12:01:00Z',
          },
        ],
      });
    }
    if (path.startsWith('/api/users/')) return ok({ id: 1, nickname: '管理员' });
    if (path === '/api/contests') return ok({ items: [], total: 0 });
    throw new Error(`Unexpected ${req.method} ${path}`);
  });

  const mounted = await mountFullApp({ userId: 2, path: '/contests/7/problems' });
  const bottomToast = () => document.querySelector('.p-toast.rhenium-contest-alert-toast')!;

  // Both bottom-right persistent alerts and both tab badges render
  await vi.waitFor(() => {
    const alerts = bottomToast().querySelectorAll('[role="alert"]');
    expect(alerts).toHaveLength(2);
    expect(bottomToast().textContent).toContain('A题数据更正');
    expect(bottomToast().textContent).toContain('样例疑问');
  });
  const navBadges = () => {
    const ann = mounted.root
      .querySelector('a[href="/contests/7/announcements"] .p-badge')
      ?.textContent?.trim();
    const clar = mounted.root
      .querySelector('a[href="/contests/7/clarifications"] .p-badge')
      ?.textContent?.trim();
    return { ann, clar };
  };
  expect(navBadges()).toEqual({ ann: '1', clar: '1' });

  // Navigate inside the SAME contest to ContestProblemPage (/contests/7/problems/0) -> active alerts SURVIVE!
  await mounted.router.push('/contests/7/problems/0');
  await vi.waitFor(() => expect(mounted.root.textContent).toContain('热身题'));
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(2);

  // Click 「查看答疑」 on ContestProblemPage with delayed list -> detail settles BEFORE list & clears immediately!
  const pendingClarList = deferred<Response>();
  holdClarList = pendingClarList;
  const viewClarBtn = Array.from(bottomToast().querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '查看答疑',
  )!;
  viewClarBtn.click();

  await vi.waitFor(() => {
    expect(mounted.router.currentRoute.value.fullPath).toBe('/contests/7/clarifications/11');
    expect(detailCalls).toBe(1);
    expect(navBadges()).toEqual({ ann: '1', clar: undefined }); // clarification tab badge cleared immediately!
  });
  // Late pre-read list response arrives with stale unread=1 -> MUST NOT resurrect clarification nav badge or toast!
  pendingClarList.resolve(
    ok([
      makeThread(11, {
        title: '样例疑问',
        user_unread_count: 1,
        last_message_at: '2026-12-26T12:01:00Z',
      }),
    ]),
  );
  await flushAsync(10);
  expect(navBadges()).toEqual({ ann: '1', clar: undefined });
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(1);

  // Click 「查看公告」 -> navigates to announcements, marks read, clears badge & alert
  const viewAnnBtn = Array.from(bottomToast().querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '查看公告',
  )!;
  viewAnnBtn.click();
  await vi.waitFor(() => {
    expect(mounted.router.currentRoute.value.fullPath).toBe('/contests/7/announcements');
    expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0);
    expect(navBadges()).toEqual({ ann: undefined, clar: undefined });
  });

  // Editing existing announcement ID 1 (same id, new content) does NOT re-alert
  announcements7 = [
    makeAnnouncement(1, { title: 'A题数据更正（修订错字）', updated_at: '2026-12-26T12:15:00Z' }),
  ];
  await mounted.router.push('/contests/7/problems');
  await flushAsync(10);
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0);
  expect(navBadges()).toEqual({ ann: undefined, clar: undefined });

  // New announcement ID 2 triggers alert; manual close keeps 「公告」 tab unread badge visible
  announcements7 = [makeAnnouncement(2, { title: 'B题新增样例' }), ...announcements7];
  await mounted.router.push('/contests/8/problems');
  await vi.waitFor(() =>
    expect(mounted.router.currentRoute.value.fullPath).toBe('/contests/8/problems'),
  );
  await mounted.router.push('/contests/7/problems');
  await vi.waitFor(() => expect(bottomToast().textContent).toContain('B题新增样例'));

  const closeBtn = bottomToast().querySelector<HTMLButtonElement>('button[aria-label="关闭提醒"]');
  expect(closeBtn).not.toBeNull();
  closeBtn!.click();
  await vi.waitFor(() => expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0));
  expect(navBadges()).toEqual({ ann: '1', clar: undefined });

  // New announcement ID 3 pops fresh alert, then leaving contest / logout clears it immediately
  announcements7 = [makeAnnouncement(3, { title: 'C题延时通知' }), ...announcements7];
  await mounted.router.push('/contests/8/problems');
  await mounted.router.push('/contests/7/problems');
  await vi.waitFor(() => expect(bottomToast().textContent).toContain('C题延时通知'));
  await mounted.router.push('/contests');
  await vi.waitFor(() => expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0));

  // Verify logout also clears active bottom-right toast
  announcements7 = [makeAnnouncement(4, { title: 'D题勘误' }), ...announcements7];
  await mounted.router.push('/contests/7/problems');
  await vi.waitFor(() => expect(bottomToast().textContent).toContain('D题勘误'));
  await mounted.auth.logout();
  await vi.waitFor(() => expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0));

  // Shared browser multi-user isolation: unmount user 2, log in as user 3 -> user 3 STILL gets alerted for all announcements!
  cleanups.pop()?.();
  await mountFullApp({ userId: 3, path: '/contests/7/problems' });
  await vi.waitFor(() => {
    expect(bottomToast().textContent).toContain('D题勘误');
    expect(bottomToast().textContent).toContain('4 条未读公告');
  });
});

it('covers filtered-list thread read, idle 10s detail polls without extra list requests, active-thread suppression, multi-thread target, stale background announcement rejection, and no-Web-Locks degradation', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-26T12:00:00Z') });

  // 1) Multi-thread unread target -> Clarifications list; active open thread suppressed while other thread alerts; manual close not reopened on maintenance
  const t11 = makeThread(11, {
    title: '会话11',
    user_unread_count: 1,
    last_message_at: '2026-12-26T12:01:00Z',
  });
  const t12 = makeThread(12, {
    title: '会话12',
    user_unread_count: 2,
    last_message_at: '2026-12-26T12:02:00Z',
  });
  let multiThreads = [t11, t12];
  const staleAnnDeferred = deferred<Response>();
  let annCall = 0;

  // Test without navigator.locks (simulated non-HTTPS environment)
  const originalLocks = navigator.locks;
  Object.defineProperty(navigator, 'locks', { configurable: true, value: undefined });
  try {
    const ctrl = await createStandaloneController({
      userId: 2,
      contest: makeContest({ id: 7 }),
      fetchImpl: async (req) => {
        const path = new URL(req.url, 'http://localhost').pathname;
        if (path.endsWith('/announcements')) {
          annCall += 1;
          if (annCall === 1) return staleAnnDeferred.promise;
          return ok([makeAnnouncement(1, { title: '最新公告' })]);
        }
        return ok(multiThreads);
      },
    });
    await vi.waitFor(() => expect(ctrl.toastStub.active).toHaveLength(1));
    expect((ctrl.toastStub.active[0]?.data as { target?: unknown })?.target).toEqual({
      name: 'Clarifications',
      params: { contestId: 7 },
    });
    expect(ctrl.controller.unreadClarifications.value).toBe(3);

    // Sync newer announcements from NotificationComponent before stale background announcement fetch settles
    await ctrl.controller.syncAnnouncements(7, [makeAnnouncement(1, { title: '最新公告' })], {
      viewingPage: true,
    });
    staleAnnDeferred.resolve(ok([makeAnnouncement(99, { title: '旧背景快照' })]));
    await flushAsync(8);
    expect(ctrl.controller.unreadAnnouncements.value).toBe(0);
    expect(ctrl.toastStub.added.some((m) => m.summary === '新比赛公告')).toBe(false);

    // Reading thread 11 while thread 12 remains updates open toast target to single thread 12
    multiThreads = [t12];
    await ctrl.controller.notifyClarificationActivity();
    await vi.waitFor(() => {
      expect((ctrl.toastStub.active[0]?.data as { target?: unknown })?.target).toEqual({
        name: 'Clarification',
        params: { contestId: 7, threadId: 12 },
      });
    });

    // Active thread suppression: while viewing thread 12, a newer reply on 12 does NOT pop, whereas thread 13 DOES pop
    ctrl.controller.handleToastClose(ctrl.toastStub.active[0]);
    ctrl.toastStub.active.length = 0;
    ctrl.activeThreadRef.value = 12;
    multiThreads = [
      makeThread(12, {
        title: '会话12',
        user_unread_count: 3,
        last_message_at: '2026-12-26T12:05:00Z',
      }),
    ];
    await ctrl.controller.refreshClarifications();
    await flushAsync(8);
    expect(ctrl.toastStub.active).toHaveLength(0);

    // Same-tab pre-read stale clarification list settling AFTER notifyClarificationActivity() cannot resurrect badge/toast
    const staleSameTabList = deferred<Response>();
    let sameTabClarCalls = 0;
    const sameTabCtrl = await createStandaloneController({
      userId: 6,
      contest: makeContest({ id: 15 }),
      fetchImpl: async (req) => {
        const path = new URL(req.url, 'http://localhost').pathname;
        if (path.endsWith('/announcements')) return ok([]);
        sameTabClarCalls += 1;
        if (sameTabClarCalls === 1) return staleSameTabList.promise;
        return ok([makeThread(51, { contest_id: 15, user_id: 6, user_unread_count: 0 })]);
      },
    });
    await vi.waitFor(() => expect(sameTabClarCalls).toBe(1));
    await sameTabCtrl.controller.notifyClarificationActivity();
    await vi.waitFor(() => expect(sameTabClarCalls).toBe(2));
    expect(sameTabCtrl.controller.unreadClarifications.value).toBe(0);
    staleSameTabList.resolve(
      ok([makeThread(51, { contest_id: 15, user_id: 6, user_unread_count: 1 })]),
    );
    await flushAsync(10);
    expect(sameTabCtrl.controller.unreadClarifications.value).toBe(0);
    expect(sameTabCtrl.toastStub.added).toHaveLength(0);

    multiThreads = [
      ...multiThreads,
      makeThread(13, {
        title: '会话13',
        user_unread_count: 1,
        last_message_at: '2026-12-26T12:06:00Z',
      }),
    ];
    await ctrl.controller.refreshClarifications();
    await vi.waitFor(() => expect(ctrl.toastStub.active).toHaveLength(1));
    expect((ctrl.toastStub.active[0]?.data as { target?: unknown })?.target).toEqual({
      name: 'Clarification',
      params: { contestId: 7, threadId: 13 },
    });
  } finally {
    Object.defineProperty(navigator, 'locks', { configurable: true, value: originalLocks });
  }

  // 2) Filtered list omitting opened thread still clears badge on first detail load, and idle 10s detail polls emit ZERO extra unfiltered list calls
  let unfilteredListCalls = 0;
  let detailCalls = 0;
  let thread11Unread = 1;
  fetchMock.mockImplementation(async (req) => {
    const url = new URL(req.url, 'http://localhost');
    const path = url.pathname;
    if (path === '/api/site/public') return ok({ site_name: 'Rhenium' });
    if (path === '/api/contests/7') return ok(makeContest({ id: 7 }));
    if (path === '/api/contests/7/problems') return ok([]);
    if (path === '/api/contests/7/announcements') return ok([]);
    if (path === '/api/contests/7/clarifications') {
      if (url.searchParams.get('status') === '2') return ok([]); // filter excludes thread 11!
      unfilteredListCalls += 1;
      return ok([makeThread(11, { user_id: 5, user_unread_count: thread11Unread })]);
    }
    if (path === '/api/contests/7/clarifications/11') {
      detailCalls += 1;
      thread11Unread = 0;
      return ok({
        thread: makeThread(11, { user_id: 5, user_unread_count: 0 }),
        messages: [
          {
            id: 701,
            thread_id: 11,
            sender_id: 1,
            sender_username: 'admin',
            sender_nickname: '管理员',
            sender_avatar_url: null,
            is_from_admin: true,
            content: '已回复',
            created_at: '2026-12-26T12:01:00Z',
          },
        ],
      });
    }
    throw new Error(`Unexpected ${req.method} ${path}`);
  });

  const mounted = await mountFullApp({
    userId: 5,
    path: '/contests/7/clarifications/11?status=2',
  });
  await vi.waitFor(() => {
    expect(detailCalls).toBe(1);
    expect(unfilteredListCalls).toBeGreaterThanOrEqual(1);
    expect(mounted.root.querySelectorAll('.p-badge')).toHaveLength(0);
  });
  const listCallsAfterOpen = unfilteredListCalls;

  // Advance 25s (two idle 10s detail polls, < 30s background poll) -> detail polls twice, ZERO extra unfiltered list calls!
  await vi.advanceTimersByTimeAsync(25_000);
  await vi.waitFor(() => expect(detailCalls).toBe(3));
  expect(unfilteredListCalls).toBe(listCallsAfterOpen);
});

it('alerts managers on new announcements and contestant clarifications and suppresses self-popup on announcements page', async () => {
  const managerContest = makeContest({
    id: 7,
    can_manage: true,
    is_registered: false,
    phase: 'upcoming',
  });
  let announcements: ContestAnnouncement[] = [makeAnnouncement(10, { title: '赛前须知' })];
  const staffThreads: ClarificationThread[] = [
    makeThread(21, {
      user_id: 99,
      title: '题面符号疑问',
      admin_unread_count: 2,
      user_unread_count: 0,
      last_message_at: '2026-12-26T12:10:00Z',
    }),
  ];

  fetchMock.mockImplementation(async (req) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    if (path === '/api/site/public') return ok({ site_name: 'Rhenium' });
    if (path === '/api/contests/7') return ok(managerContest);
    if (path === '/api/contests/7/problems') return ok([]);
    if (path === '/api/contests/7/problems/statistics') return ok([]);
    if (path === '/api/contests/7/announcements') return ok(announcements);
    if (path === '/api/contests/7/clarifications') return ok(staffThreads);
    if (path === '/api/admin/contests/7/announcements' && req.method === 'POST') {
      const body = (await req.json()) as { title: string; content: string };
      const created = makeAnnouncement(11, { title: body.title, content: body.content });
      announcements = [created, ...announcements];
      return ok(created);
    }
    if (path.startsWith('/api/users/')) return ok({ id: 1, nickname: '管理员' });
    throw new Error(`Unexpected ${req.method} ${path}`);
  });

  const mounted = await mountFullApp({
    userId: 1,
    perms: ['contest:update:all'],
    path: '/contests/7/problems',
  });
  const bottomToast = () => document.querySelector('.p-toast.rhenium-contest-alert-toast')!;

  // Manager gets BOTH upcoming new-announcement alert and new contestant clarification alert + badges
  await vi.waitFor(() => {
    expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(2);
    expect(bottomToast().textContent).toContain('赛前须知');
    expect(bottomToast().textContent).toContain('收到新的比赛答疑');
    expect(bottomToast().textContent).toContain('题面符号疑问');
  });
  const badges = Array.from(mounted.root.querySelectorAll('.p-badge')).map((el) =>
    el.textContent?.trim(),
  );
  expect(badges).toEqual(['1', '2']);

  // Navigate to announcements page and publish a new announcement -> marks read cleanly with ZERO self-popup
  await mounted.router.push('/contests/7/announcements');
  await vi.waitFor(() => expect(mounted.root.textContent).toContain('赛前须知'));
  const publishBtn = Array.from(mounted.root.querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '发布公告',
  )!;
  publishBtn.click();
  const titleInput = await vi.waitFor(() => {
    const el = document.querySelector<HTMLInputElement>('#announcement-title');
    if (!el) throw new Error('missing title');
    return el;
  });
  titleInput.value = '管理员自发公告';
  titleInput.dispatchEvent(new Event('input'));
  const editor = document.querySelector<HTMLTextAreaElement>('[data-testid="md-editor"]')!;
  editor.value = '正文内容';
  editor.dispatchEvent(new Event('input'));
  const submitBtn = document.querySelector<HTMLButtonElement>(
    '[role="dialog"] button[type="submit"]',
  )!;
  await vi.waitFor(() => expect(submitBtn.disabled).toBe(false));
  submitBtn.click();

  await vi.waitFor(() => expect(mounted.root.textContent).toContain('管理员自发公告'));
  await nextTick();
  expect(bottomToast().textContent).not.toContain('管理员自发公告');
  expect(readStored(1, 7).readAnnouncementIds).toContain(11);
});

it('stops all contest polling, storage reactions, and stale writes after leaving a contest while preserving alerts across same-contest routes', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-26T12:00:00Z') });

  // 1) Standalone binding token: old source unbind cannot detach a newer source, and unbind + Home + visibilitychange triggers ZERO requests
  const requestedContests: number[] = [];
  const standalone = await createStandaloneController({
    userId: 2,
    contest: makeContest({ id: 7 }),
    fetchImpl: async (req) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      const match = path.match(/^\/api\/contests\/(\d+)\//);
      if (match) requestedContests.push(Number(match[1]));
      return ok([]);
    },
  });
  await vi.waitFor(() => expect(requestedContests).toEqual([7, 7]));
  const unbindReplacement = standalone.controller.bindSource({
    contest: () => standalone.contestRef.value,
    openContent: () => standalone.openRef.value,
    viewingAnnouncements: () => standalone.viewingAnnRef.value,
    activeClarificationThreadId: () => standalone.activeThreadRef.value,
  });
  // Unbinding the older source from createStandaloneController leaves replacement active; then unbinding replacement + leaving stops everything
  const unbindOlder = standalone.controller.bindSource({
    contest: () => standalone.contestRef.value,
    openContent: () => standalone.openRef.value,
    viewingAnnouncements: () => standalone.viewingAnnRef.value,
    activeClarificationThreadId: () => standalone.activeThreadRef.value,
  });
  unbindReplacement(); // older than unbindOlder -> no-op
  unbindOlder(); // detaches active source
  await standalone.router.push('/contests');
  setVisibility('hidden');
  setVisibility('visible');
  await vi.advanceTimersByTimeAsync(60_000);
  expect(requestedContests).toEqual([7, 7]);
  standalone.controller.dispose();

  // 2) Full-app flow: same-contest navigation preserves cards; leaving to Home stops visibility/storage/60s polling & rejects late in-flight writes
  const contest7 = makeContest({ id: 7, can_manage: false, is_registered: true });
  const contestRequests: string[] = [];
  let holdLateAnn: ReturnType<typeof deferred<Response>> | undefined;
  let annReqCount = 0;

  fetchMock.mockImplementation(async (req) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    if (path.startsWith('/api/contests/7/')) contestRequests.push(path);
    if (path === '/api/site/public') return ok({ site_name: 'Rhenium' });
    if (path === '/api/contests/7') return ok(contest7);
    if (path === '/api/contests/7/problems') {
      return ok([
        {
          problem_id: 201,
          display_seq: 0,
          title: '热身题',
          time_limit_ms: 1000,
          memory_limit_mb: 128,
          stack_limit_mb: 64,
          submission_count: 1,
          ac_count: 1,
          progress: 'accepted',
        },
      ]);
    }
    if (path === '/api/contests/7/problems/statistics') return ok([]);
    if (path === '/api/contests/7/problems/0') {
      return ok({
        problem_id: 201,
        display_seq: 0,
        title: '热身题',
        time_limit_ms: 1000,
        memory_limit_mb: 128,
        stack_limit_mb: 64,
        submission_count: 1,
        ac_count: 1,
        progress: 'accepted',
        creator_username: 'admin',
        creator_nickname: '管理员',
        judge_mode: 'default',
        examples: [],
        languages: [],
      });
    }
    if (path === '/api/contests/7/announcements') {
      annReqCount += 1;
      if (holdLateAnn) {
        const pending = holdLateAnn;
        holdLateAnn = undefined;
        return pending.promise;
      }
      return ok([makeAnnouncement(1, { title: '赛内公告' })]);
    }
    if (path === '/api/contests/7/clarifications') {
      return ok([makeThread(11, { title: '赛内答疑', user_unread_count: 1 })]);
    }
    return ok({ items: [], total: 0 });
  });

  const mounted = await mountFullApp({ userId: 2, path: '/contests/7/problems' });
  const bottomToast = () => document.querySelector('.p-toast.rhenium-contest-alert-toast')!;

  await vi.waitFor(() => {
    expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(2);
  });

  // Same-contest navigation keeps bottom-right cards alive
  await mounted.router.push('/contests/7/problems/0');
  await vi.waitFor(() => expect(mounted.root.textContent).toContain('热身题'));
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(2);

  // Trigger one more background poll that stays in-flight while leaving contest 7 to Home ('/')
  const lateAnn = deferred<Response>();
  holdLateAnn = lateAnn;
  await vi.advanceTimersByTimeAsync(CONTEST_ALERT_POLL_MS);
  await vi.waitFor(() => expect(annReqCount).toBe(2));

  await mounted.router.push('/');
  await vi.waitFor(() => expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0));

  const storageKey = contestAlertStorageKey(2, 7);
  const requestsAtExit = contestRequests.length;
  const storedAtExit = window.localStorage.getItem(storageKey);

  // Settle late pre-exit response, hide -> show tab, fire storage event, advance 60s -> ZERO new contest requests, ZERO cards, ZERO writes
  lateAnn.resolve(ok([makeAnnouncement(99, { title: '离赛迟到公告' })]));
  await flushAsync(10);
  setVisibility('hidden');
  setVisibility('visible');
  dispatchStorageChange(storageKey);
  await vi.advanceTimersByTimeAsync(60_000);
  await flushAsync(10);

  expect(contestRequests.length).toBe(requestsAtExit);
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0);
  expect(window.localStorage.getItem(storageKey)).toBe(storedAtExit);
});

it('never marks announcements read from late background polls or unrendered failed/pending announcement page fetches until NotificationComponent displays them visibly', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-26T12:00:00Z') });
  const contest7 = makeContest({ id: 7, can_manage: false, is_registered: true });
  let annRequestIndex = 0;
  let lateBgAnn: ReturnType<typeof deferred<Response>> | undefined;
  let pagePendingAnn: ReturnType<typeof deferred<Response>> | undefined;
  let pageRetryAnn: ReturnType<typeof deferred<Response>> | undefined;

  fetchMock.mockImplementation(async (req) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    if (path === '/api/site/public') return ok({ site_name: 'Rhenium' });
    if (path === '/api/contests/7') return ok(contest7);
    if (path === '/api/contests/7/problems') return ok([]);
    if (path === '/api/contests/7/problems/statistics') return ok([]);
    if (path === '/api/contests/7/clarifications') return ok([]);
    if (path.startsWith('/api/users/')) return ok({ id: 1, nickname: '管理员' });
    if (path === '/api/contests/7/announcements') {
      annRequestIndex += 1;
      if (annRequestIndex === 1) return ok([makeAnnouncement(1, { title: '首条公告' })]);
      if (annRequestIndex === 2) {
        lateBgAnn = deferred<Response>();
        return lateBgAnn.promise;
      }
      if (annRequestIndex === 3) {
        pagePendingAnn = deferred<Response>();
        return pagePendingAnn.promise;
      }
      pageRetryAnn = deferred<Response>();
      return pageRetryAnn.promise;
    }
    throw new Error(`Unexpected ${req.method} ${path}`);
  });

  const mounted = await mountFullApp({ userId: 2, path: '/contests/7/problems' });
  const bottomToast = () => document.querySelector('.p-toast.rhenium-contest-alert-toast')!;
  const annBadge = () =>
    mounted.root.querySelector('a[href="/contests/7/announcements"] .p-badge')?.textContent?.trim();

  // Initial background poll shows badge=1 and alert for announcement 1
  await vi.waitFor(() => {
    expect(annBadge()).toBe('1');
    expect(bottomToast().textContent).toContain('首条公告');
  });

  // Start second background poll on problems tab, then navigate to announcements page while it is still in-flight
  await vi.advanceTimersByTimeAsync(CONTEST_ALERT_POLL_MS);
  await vi.waitFor(() => expect(lateBgAnn).toBeDefined());

  await mounted.router.push('/contests/7/announcements');
  await vi.waitFor(() => expect(pagePendingAnn).toBeDefined());

  // Late background poll settles with [2, 1] while NotificationComponent GET is still pending -> MUST NOT mark 1 or 2 read
  lateBgAnn!.resolve(
    ok([
      makeAnnouncement(2, { title: '迟到后台公告' }),
      makeAnnouncement(1, { title: '首条公告' }),
    ]),
  );
  await flushAsync(10);
  expect(readStored(2, 7).readAnnouncementIds).toEqual([]);
  expect(annBadge()).toBe('1');
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(1);

  // Hide and restore tab while NotificationComponent GET is still pending -> background cache MUST NOT mark read
  setVisibility('hidden');
  setVisibility('visible');
  await flushAsync(10);
  expect(readStored(2, 7).readAnnouncementIds).toEqual([]);
  expect(annBadge()).toBe('1');

  // Fail NotificationComponent GET with 500, hide and restore tab -> STILL MUST NOT mark read
  pagePendingAnn!.resolve(
    Response.json({ code: 'INTERNAL_ERROR', message: 'boom' }, { status: 500 }),
  );
  await vi.waitFor(() => expect(mounted.root.textContent).toContain('公告加载失败'));
  setVisibility('hidden');
  setVisibility('visible');
  await flushAsync(10);
  expect(readStored(2, 7).readAnnouncementIds).toEqual([]);
  expect(annBadge()).toBe('1');
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(1);

  // Click Retry while visible, hide tab before response returns, resolve while hidden -> MUST NOT mark read while hidden
  const retryBtn = Array.from(mounted.root.querySelectorAll<HTMLButtonElement>('button')).find(
    (btn) => btn.textContent?.trim() === '重试',
  )!;
  retryBtn.click();
  await vi.waitFor(() => expect(pageRetryAnn).toBeDefined());
  setVisibility('hidden');
  pageRetryAnn!.resolve(
    ok([
      makeAnnouncement(2, { title: '迟到后台公告' }),
      makeAnnouncement(1, { title: '首条公告' }),
    ]),
  );
  await flushAsync(10);
  expect(readStored(2, 7).readAnnouncementIds).toEqual([]);

  // Return tab to visible -> NotificationComponent re-syncs actually loaded rows -> NOW marks read and clears badge & alert
  setVisibility('visible');
  await vi.waitFor(() => {
    expect(readStored(2, 7).readAnnouncementIds).toEqual([2, 1]);
    expect(annBadge()).toBeUndefined();
    expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0);
  });
});

it('keeps manually closed PrimeVue alert cards closed when unread counts shrink and protects newer cards from stale closes', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-26T12:00:00Z') });

  // 1) Slot manager unit check with Vue reactive proxies + stale close after replacement
  const stub = makeToastStub();
  const proxyList = reactive<ToastMessageOptions[]>([]);
  const proxiedToast = {
    add: vi.fn((msg: ToastMessageOptions) => {
      stub.toast.add(msg);
      proxyList.push(msg);
    }),
    remove: vi.fn((msg: ToastMessageOptions) => {
      stub.toast.remove(msg);
      const idx = proxyList.findIndex(
        (item) =>
          (item.data as { instanceId?: number })?.instanceId ===
          (msg.data as { instanceId?: number })?.instanceId,
      );
      if (idx >= 0) proxyList.splice(idx, 1);
    }),
    removeGroup: vi.fn(),
    removeAllGroups: vi.fn(),
  };
  const slotManager = createToastSlotManager(
    proxiedToast as unknown as ReturnType<typeof import('primevue/usetoast').useToast>,
  );
  const tA = makeThread(11, { title: '会话A', user_unread_count: 1 });
  const tB = makeThread(12, { title: '会话B', user_unread_count: 1 });
  const tC = makeThread(13, { title: '会话C', user_unread_count: 1 });
  slotManager.apply('clarification', buildClarificationToast('g', 7, false, [tA, tB], 2), true);
  expect(proxiedToast.add).toHaveBeenCalledTimes(1);
  const firstProxy = proxyList[0]!;
  slotManager.handleClose(firstProxy); // PrimeVue passes reactive proxy
  slotManager.apply('clarification', buildClarificationToast('g', 7, false, [tB], 1), false);
  expect(proxiedToast.add).toHaveBeenCalledTimes(1); // MUST NOT reopen
  slotManager.apply('clarification', buildClarificationToast('g', 7, false, [tB, tC], 2), true);
  expect(proxiedToast.add).toHaveBeenCalledTimes(2);
  // Stale close from firstProxy cannot clear the newer second card
  slotManager.handleClose(firstProxy);
  slotManager.apply('clarification', buildClarificationToast('g', 7, false, [tC], 1), false);
  expect(proxiedToast.add).toHaveBeenCalledTimes(3); // Second card was still open, so retargeted cleanly

  // 2) Real PrimeVue <Toast> full-app test for BOTH clarifications AND announcements
  const contest7 = makeContest({ id: 7, can_manage: false, is_registered: true });
  let announcements: ContestAnnouncement[] = [
    makeAnnouncement(1, { title: '公告一' }),
    makeAnnouncement(2, { title: '公告二' }),
  ];
  let threads: ClarificationThread[] = [
    makeThread(11, {
      title: '会话A',
      user_unread_count: 1,
      last_message_at: '2026-12-26T12:01:00Z',
    }),
    makeThread(12, {
      title: '会话B',
      user_unread_count: 1,
      last_message_at: '2026-12-26T12:02:00Z',
    }),
  ];

  fetchMock.mockImplementation(async (req) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    if (path === '/api/site/public') return ok({ site_name: 'Rhenium' });
    if (path === '/api/contests/7') return ok(contest7);
    if (path === '/api/contests/7/problems') return ok([]);
    if (path === '/api/contests/7/problems/statistics') return ok([]);
    if (path === '/api/contests/7/announcements') return ok(announcements);
    if (path === '/api/contests/7/clarifications') return ok(threads);
    throw new Error(`Unexpected ${req.method} ${path}`);
  });

  const mounted = await mountFullApp({ userId: 2, path: '/contests/7/problems' });
  const bottomToast = () => document.querySelector('.p-toast.rhenium-contest-alert-toast')!;
  const navBadges = () => ({
    ann: mounted.root
      .querySelector('a[href="/contests/7/announcements"] .p-badge')
      ?.textContent?.trim(),
    clar: mounted.root
      .querySelector('a[href="/contests/7/clarifications"] .p-badge')
      ?.textContent?.trim(),
  });

  await vi.waitFor(() => {
    expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(2);
    expect(navBadges()).toEqual({ ann: '2', clar: '2' });
  });

  // Manually close BOTH PrimeVue cards via real close buttons
  for (const btn of Array.from(
    bottomToast().querySelectorAll<HTMLButtonElement>('button[aria-label="关闭提醒"]'),
  )) {
    btn.click();
  }
  await vi.waitFor(() => expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0));
  expect(navBadges()).toEqual({ ann: '2', clar: '2' });

  // Another tab reads announcement 1 and clarification 11 -> remaining unread shrinks to (1, 1) -> badges shrink, cards DO NOT reopen!
  threads = [threads[1]!];
  const current = readStored(2, 7);
  window.localStorage.setItem(
    contestAlertStorageKey(2, 7),
    JSON.stringify({
      readAnnouncementIds: [1],
      alertedAnnouncementIds: current.alertedAnnouncementIds,
      alertedClarifications: { '12': 'user:1:2026-12-26T12:02:00Z' },
      clarificationRevision: current.clarificationRevision + 1,
    }),
  );
  dispatchStorageChange(contestAlertStorageKey(2, 7));

  await vi.waitFor(() => expect(navBadges()).toEqual({ ann: '1', clar: '1' }));
  await flushAsync(10);
  expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(0);

  // Genuinely NEW announcement 3 and NEW reply on thread 12 DO reopen both cards!
  announcements = [makeAnnouncement(3, { title: '公告三' }), ...announcements];
  threads = [
    makeThread(12, {
      title: '会话B',
      user_unread_count: 2,
      last_message_at: '2026-12-26T12:10:00Z',
    }),
  ];
  await vi.advanceTimersByTimeAsync(CONTEST_ALERT_POLL_MS);
  await vi.waitFor(() => {
    expect(bottomToast().querySelectorAll('[role="alert"]')).toHaveLength(2);
    expect(bottomToast().textContent).toContain('公告三');
    expect(bottomToast().textContent).toContain('会话B');
    expect(navBadges()).toEqual({ ann: '2', clar: '2' });
  });
});

it('pins memory fallback per key on write-only localStorage failures for both empty and pre-populated storage', async () => {
  vi.useFakeTimers({ now: new Date('2026-12-26T12:00:00Z') });

  // 1) Direct adapter check: getItem succeeds (empty AND stale pre-populated), ONLY setItem throws QuotaExceededError
  const staleKey = contestAlertStorageKey(2, 77);
  window.localStorage.setItem(
    staleKey,
    JSON.stringify({
      readAnnouncementIds: [1],
      alertedAnnouncementIds: [1],
      alertedClarifications: { '11': 'user:1:2026-12-26T12:01:00Z' },
      clarificationRevision: 2,
    }),
  );
  const emptyKey = contestAlertStorageKey(2, 78);
  const setItemSpy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new DOMException('Quota exceeded', 'QuotaExceededError');
  });

  try {
    const adapter = createAlertStorageAdapter();
    expect(adapter.read(emptyKey).readAnnouncementIds).toEqual([]);
    adapter.write(emptyKey, {
      readAnnouncementIds: [2],
      alertedAnnouncementIds: [2],
      alertedClarifications: {},
      clarificationRevision: 4,
    });
    expect(adapter.read(emptyKey).readAnnouncementIds).toEqual([2]);
    expect(adapter.read(emptyKey).clarificationRevision).toBe(4);

    // Pre-populated readable key starts from persisted state, then pins memory copy after write failure
    const initialStale = adapter.read(staleKey);
    expect(initialStale.readAnnouncementIds).toEqual([1]);
    expect(initialStale.clarificationRevision).toBe(2);
    adapter.write(staleKey, {
      ...initialStale,
      readAnnouncementIds: [1, 2],
      clarificationRevision: 5,
    });
    expect(adapter.read(staleKey).readAnnouncementIds).toEqual([1, 2]);
    expect(adapter.read(staleKey).clarificationRevision).toBe(5);

    // 2) Full controller check with ONLY setItem failing: empty storage (contest 81) + pre-populated storage (contest 82)
    setItemSpy.mockRestore();
    window.localStorage.setItem(
      contestAlertStorageKey(2, 82),
      JSON.stringify({
        readAnnouncementIds: [1],
        alertedAnnouncementIds: [1],
        alertedClarifications: { '11': 'user:1:2026-12-26T12:01:00Z' },
        clarificationRevision: 2,
      }),
    );
    const writeOnlyFailSpy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new DOMException('Quota exceeded', 'QuotaExceededError');
    });

    try {
      for (const [contestId, seeded] of [
        [81, false],
        [82, true],
      ] as const) {
        const ann1 = makeAnnouncement(1, { contest_id: contestId, title: '旧公告1' });
        const ann2 = makeAnnouncement(2, { contest_id: contestId, title: '新公告2' });
        const announcements = seeded ? [ann2, ann1] : [ann2];
        let threads: ClarificationThread[] = seeded
          ? [
              makeThread(11, {
                contest_id: contestId,
                user_unread_count: 1,
                last_message_at: '2026-12-26T12:01:00Z',
              }),
              makeThread(12, {
                contest_id: contestId,
                user_unread_count: 1,
                last_message_at: '2026-12-26T12:02:00Z',
              }),
            ]
          : [
              makeThread(11, {
                contest_id: contestId,
                user_unread_count: 1,
                last_message_at: '2026-12-26T12:01:00Z',
              }),
            ];
        let clarCalls = 0;
        let holdClar: ReturnType<typeof deferred<Response>> | undefined;
        let annCalls = 0;

        const ctrl = await createStandaloneController({
          userId: 2,
          contest: makeContest({ id: contestId }),
          fetchImpl: async (req) => {
            const path = new URL(req.url, 'http://localhost').pathname;
            if (path.endsWith('/announcements')) {
              annCalls += 1;
              return ok(announcements);
            }
            clarCalls += 1;
            if (holdClar) {
              const pending = holdClar;
              holdClar = undefined;
              return pending.promise;
            }
            return ok(threads);
          },
        });

        await vi.waitFor(() => {
          expect(annCalls).toBe(1);
          expect(clarCalls).toBe(1);
          expect(ctrl.toastStub.added).toHaveLength(2);
        });
        // Seeded contest 82 preserves read announcement 1 -> unread is only 1 (ann2), not 2
        expect(ctrl.controller.unreadAnnouncements.value).toBe(1);

        // Mark announcements read -> unread stays 0 across multi-round polls & stray storage event
        await ctrl.controller.syncAnnouncements(contestId, announcements, { viewingPage: true });
        expect(ctrl.controller.unreadAnnouncements.value).toBe(0);

        // Exercise revision bump + in-flight stale poll retry convergence under write-only failure
        const staleClar = deferred<Response>();
        holdClar = staleClar;
        const stalePollPromise = ctrl.controller.refreshClarifications();
        await vi.waitFor(() => expect(clarCalls).toBe(2));
        threads = []; // user read all threads
        await ctrl.controller.notifyClarificationActivity();
        await vi.waitFor(() => expect(ctrl.controller.unreadClarifications.value).toBe(0));
        // Resolve older pre-read poll -> detects revision mismatch, triggers ONE converged retry, stays at 0 unread & zero re-pop!
        staleClar.resolve(
          ok([
            makeThread(11, {
              contest_id: contestId,
              user_unread_count: 1,
              last_message_at: '2026-12-26T12:01:00Z',
            }),
          ]),
        );
        await stalePollPromise;
        await flushAsync(12);
        const clarCallsAfterConverge = clarCalls;
        expect(ctrl.controller.unreadClarifications.value).toBe(0);
        expect(ctrl.toastStub.added).toHaveLength(2);

        // Advance two full 30s poll cycles + dispatch stale storage event -> NO re-alerts, NO read regression, NO retry loop
        dispatchStorageChange(contestAlertStorageKey(2, contestId));
        await vi.advanceTimersByTimeAsync(CONTEST_ALERT_POLL_MS * 2);
        await flushAsync(10);
        expect(ctrl.controller.unreadAnnouncements.value).toBe(0);
        expect(ctrl.controller.unreadClarifications.value).toBe(0);
        expect(ctrl.toastStub.added).toHaveLength(2);
        expect(clarCalls).toBe(clarCallsAfterConverge + 2);
        ctrl.controller.dispose();
      }
    } finally {
      writeOnlyFailSpy.mockRestore();
    }
  } finally {
    setItemSpy.mockRestore();
  }
});
