import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick, ref, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { ProblemWrite } from './problemApi';
import { useProblemEditor, validateProblemDraft } from './problemEditor';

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

async function mountEditor(mode = 'spj', id = ref<number>(), editing = false) {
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
      editor = useProblemEditor(id, editing);
      return () => null;
    },
  })
    .use(router)
    .use(ToastService)
    .provide(authSessionKey, session);
  app.mount(container);
  if (!editor) throw new Error('Editor setup failed');
  if (!editing) {
    editor.changeMode(mode);
    editor.draft.value.spj_code = 'checker draft';
    editor.draft.value.spj_language = 'C++';
  }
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
  [{ ok: false }, ''],
  [{ ok: 'true' }, ''],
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

const enabled = [
  { id: 1, name: 'C++ 11', is_spj: true, sort_order: 0 },
  { id: 2, name: 'C++ 17', is_spj: true, sort_order: 1 },
  { id: 3, name: 'C++ 20 With O2', is_spj: true, sort_order: 2 },
  { id: 4, name: 'Python 3', is_spj: false, sort_order: 3 },
];

function deferredResponse() {
  let release: (result: Response) => void = () => {};
  const response = new Promise<Response>((resolve) => {
    release = resolve;
  });
  return { response, release };
}

function adminDetail(id: number, spj_language: string) {
  return {
    id,
    created_by: 8,
    title: '题目',
    visibility: 2,
    time_limit_ms: 1000,
    memory_limit_mb: 512,
    stack_limit_mb: 512,
    examples: [],
    tags: [],
    language_ids: [1, 99],
    judge_mode: 'spj',
    spj_code: 'int main() {}',
    spj_language,
  };
}

it.each([true, false])(
  'defaults a hydrated blank SPJ language when languages arrive first: %s',
  async (languagesFirst) => {
    const languageRequest = deferredResponse();
    const detailRequest = deferredResponse();
    fetchResponse.mockImplementation(async (request) => {
      if (request.url.endsWith('/api/languages')) return languageRequest.response;
      if (request.url.endsWith('/api/admin/problems/1')) return detailRequest.response;
      return response([]);
    });
    const editor = await mountEditor('spj', ref(1), true);
    if (languagesFirst) {
      languageRequest.release(response(enabled));
      await vi.waitFor(() => expect(editor.spjLanguages.value).toHaveLength(3));
      detailRequest.release(response(adminDetail(1, '')));
    } else {
      detailRequest.release(response(adminDetail(1, '')));
      await vi.waitFor(() => expect(editor.draft.value.title).toBe('题目'));
      expect(editor.draft.value.spj_language).toBe('');
      languageRequest.release(response(enabled));
    }
    await vi.waitFor(() => expect(editor.draft.value.spj_language).toBe('C++ 11'));
    expect(editor.draft.value.language_ids).toEqual([1]);
    expect(editor.saveIssue.value?.message).toBe('请先编译当前判题代码。');
  },
);

it('preserves saved and selected checker languages through edits and mode switches, then defaults the next problem', async () => {
  const id = ref(1);
  fetchResponse.mockImplementation(async (request) => {
    if (request.url.endsWith('/api/languages')) return response(enabled);
    if (request.url.endsWith('/api/admin/problems/1')) return response(adminDetail(1, 'C++ 17'));
    if (request.url.endsWith('/api/admin/problems/2')) return response(adminDetail(2, ''));
    return response([]);
  });
  const editor = await mountEditor('spj', id, true);
  await vi.waitFor(() => expect(editor.draft.value.spj_language).toBe('C++ 17'));
  await vi.waitFor(() => expect(editor.saveIssue.value).toBeNull());
  editor.draft.value.title = '新标题';
  expect(editor.saveIssue.value).toBeNull();
  editor.draft.value.spj_language = 'C++ 20 With O2';
  editor.changeMode('interactive');
  expect(editor.draft.value.spj_language).toBe('C++ 20 With O2');
  expect(editor.draft.value.spj_code).toBe('');
  editor.draft.value.spj_code = 'different code';
  editor.changeMode('spj');
  expect(editor.draft.value.spj_language).toBe('C++ 20 With O2');
  expect(editor.draft.value.spj_code).toBe('');
  editor.changeMode('default');
  expect(editor.draft.value.spj_language).toBe('');
  id.value = 2;
  await vi.waitFor(() => expect(editor.draft.value.spj_language).toBe('C++ 11'));
  expect(editor.saveIssue.value?.field).toBe('checker');
});

it('falls back to the first enabled SPJ language when C++ 11 is absent', async () => {
  fetchResponse.mockImplementation(async (request) =>
    response(request.url.endsWith('/api/languages') ? enabled.slice(1) : []),
  );
  const editor = await mountEditor();
  await vi.waitFor(() => expect(editor.draft.value.spj_language).toBe('C++ 17'));
  editor.draft.value.spj_language = 'Python 3';
  await nextTick();
  expect(editor.draft.value.spj_language).toBe('C++ 17');
});

function validDraft(): ProblemWrite {
  return {
    title: '题目',
    description: '',
    input_desc: '',
    output_desc: '',
    hint: '',
    display_id: ' test-01 ',
    visibility: 2,
    time_limit_ms: 100,
    memory_limit_mb: 16,
    stack_limit_mb: 2048,
    examples: [{ input: '', output: '' }],
    tag_ids: [],
    language_ids: [1],
    judge_mode: 'default',
    judge_case_mode: 'fail_fast',
    spj_code: '',
    spj_language: '',
    code_share: false,
    open_case_result: true,
    remove_end_blank: true,
  };
}

it('counts mixed Unicode titles and checker languages by code point', () => {
  const draft = validDraft();
  draft.title = '  中文ab' + '😀'.repeat(124) + '  ';
  draft.spj_language = '测试' + '😀'.repeat(14);
  expect(validateProblemDraft(draft)).toBeNull();
  expect(validateProblemDraft({ ...draft, title: draft.title.trim() + '😀' })?.field).toBe('title');
  expect(validateProblemDraft({ ...draft, spj_language: `${draft.spj_language}😀` })?.field).toBe(
    'checker',
  );
});

it.each(['input', 'output'] as const)(
  'validates the sample %s independently at 65,536 UTF-8 bytes',
  (side) => {
    const value = '题'.repeat(21845) + 'a';
    const input = { input: value, output: value };
    const draft = { ...validDraft(), examples: [input], spj_code: value };
    expect(validateProblemDraft(draft)).toBeNull();
    expect(
      validateProblemDraft({ ...draft, examples: [{ ...input, [side]: value + 'a' }] })?.field,
    ).toBe(`sample-${side}-0`);
    expect(validateProblemDraft({ ...draft, spj_code: value + 'a' })?.field).toBe('checker');
    expect(validateProblemDraft({ ...draft, examples: [{ ...input, [side]: '\0' }] })?.field).toBe(
      `sample-${side}-0`,
    );
  },
);

it.each([
  'title',
  'display_id',
  'description',
  'input_desc',
  'output_desc',
  'hint',
  'spj_code',
  'spj_language',
] as const)('rejects NUL in %s', (field) =>
  expect(validateProblemDraft({ ...validDraft(), [field]: 'text\0' })).not.toBeNull(),
);

it('rejects invalid scalars, collection limits, and disabled language IDs', () => {
  const draft = validDraft();
  expect(validateProblemDraft(draft, new Set([1]))).toBeNull();
  expect(validateProblemDraft(draft, new Set([2]))?.field).toBe('language_ids');
  const invalid = [
    { display_id: '中文' },
    { visibility: 3 },
    { time_limit_ms: 30001 },
    { time_limit_ms: 100.5 },
    { memory_limit_mb: 15 },
    { stack_limit_mb: 2049 },
    { language_ids: [] },
    { language_ids: Array.from({ length: 51 }, (_, i) => i + 1) },
    { tag_ids: Array.from({ length: 21 }, (_, i) => i + 1) },
    { examples: Array.from({ length: 21 }, () => ({ input: '', output: '' })) },
  ];
  for (const value of invalid) expect(validateProblemDraft({ ...draft, ...value })).not.toBeNull();
});

it('selects only the canonical C and C++ languages for a new problem in catalog order', async () => {
  fetchResponse.mockImplementation(async (request) =>
    response(
      request.url.endsWith('/api/languages')
        ? [{ id: 5, name: 'C 11', is_spj: false, sort_order: 0 }, ...enabled]
        : [],
    ),
  );
  const editor = await mountEditor('default');
  await vi.waitFor(() => expect(editor.draft.value.language_ids).toEqual([5, 1]));
});
