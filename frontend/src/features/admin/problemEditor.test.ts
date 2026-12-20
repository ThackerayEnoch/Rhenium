import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, ref, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import { useProblemEditor } from './problemEditor';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

function response(data: unknown) {
  return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
}

let app: App | undefined;
let root: HTMLElement | undefined;

async function mountEditor(mode = 'spj') {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', name: 'Home', component: { render: () => null } }],
  });
  await router.push('/');
  const session = createAuthSession(authApi);
  session.state.status = 'authenticated';
  session.state.user = {
    id: 8,
    username: 'editor',
    nickname: 'Editor',
    password_initialized: true,
    roles: [],
    perms: ['problem:update'],
  };
  let editor: ReturnType<typeof useProblemEditor> | undefined;
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    setup() {
      editor = useProblemEditor(ref(undefined), false);
      return () => null;
    },
  })
    .use(router)
    .provide(authSessionKey, session);
  app.mount(container);
  if (!editor) throw new Error('Editor setup failed');
  editor.changeMode(mode);
  editor.draft.value.spj_code = 'checker draft';
  editor.draft.value.spj_language = 'C++';
  return editor;
}

function serveCompile(result: (request: Request) => Promise<Response>) {
  fetchResponse.mockImplementation((request) =>
    request.method === 'POST' ? result(request) : Promise.resolve(response([])),
  );
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

it.each(['spj', 'interactive'])(
  'confirms the current %s draft on successful compilation',
  async (mode) => {
    serveCompile(async (request) => {
      expect(new URL(request.url, 'http://localhost').pathname).toBe(
        `/api/admin/problems/compile-${mode}`,
      );
      expect(await request.json()).toEqual({ code: 'checker draft', language: 'C++' });
      return response({ ok: true });
    });
    const editor = await mountEditor(mode);
    expect(editor.isCompiled.value).toBe(false);
    expect(await editor.verifyChecker()).toBe(true);
    expect(editor.isCompiled.value).toBe(true);
    expect(editor.diagnostic.value).toBe('');
  },
);

it.each([
  [{ ok: false, compile_output: 'error: invalid checker' }, 'error: invalid checker'],
  [{ ok: false }, '编译未通过。'],
  [{ ok: 'true' }, '编译未通过。'],
])('displays the diagnostic for %j without confirming success', async (result, message) => {
  serveCompile(async () => response(result));
  const editor = await mountEditor();
  expect(await editor.verifyChecker()).toBe(false);
  expect(editor.isCompiled.value).toBe(false);
  expect(editor.diagnostic.value).toBe(message);
  editor.draft.value.spj_code = 'revised draft';
  expect(editor.diagnostic.value).toBe('');
});

it.each([
  ['spj_code', 'revised draft'],
  ['spj_language', 'C'],
  ['judge_mode', 'interactive'],
] as const)(
  'clears successful feedback when %s changes, including after reverting',
  async (field, value) => {
    serveCompile(async () => response({ ok: true }));
    const editor = await mountEditor();
    expect(await editor.verifyChecker()).toBe(true);
    const original = editor.draft.value[field];
    if (original == null) throw new Error(`The initial checker draft is missing ${field}`);
    editor.draft.value[field] = value;
    expect(editor.isCompiled.value).toBe(false);
    editor.draft.value[field] = original;
    expect(editor.isCompiled.value).toBe(false);
  },
);

it.each([
  ['late success', () => response({ ok: true })],
  ['late diagnostic', () => response({ ok: false, compile_output: 'old diagnostic' })],
  [
    'late HTTP error',
    () => Response.json({ code: 'UNAVAILABLE', message: 'old error' }, { status: 503 }),
  ],
] as const)(
  'ignores a superseded %s even if the draft values return to the original snapshot',
  async (_, result) => {
    let releaseResponse: ((response: Response) => void) | undefined;
    const pending = new Promise<Response>((resolve) => {
      releaseResponse = resolve;
    });
    serveCompile(() => pending);
    const editor = await mountEditor();
    const original = editor.draft.value.spj_code;
    const compiling = editor.verifyChecker();
    editor.draft.value.spj_code = 'revised draft';
    editor.draft.value.spj_code = original;
    releaseResponse?.(result());
    expect(await compiling).toBe(false);
    expect(editor.isCompiled.value).toBe(false);
    expect(editor.diagnostic.value).toBe('');
  },
);
