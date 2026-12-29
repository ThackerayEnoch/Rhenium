import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, defineComponent, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { SubmissionStatus } from '@/features/submissions/api';
import { clearPreferredLanguage } from '@/features/submissions/languagePreference';
import {
  createSubmissionWorkspace,
  submissionWorkspaceKey,
} from '@/features/submissions/workspace';
import ProblemSubmission from './ProblemSubmission.vue';

vi.mock('vue-codemirror6', () => ({
  default: defineComponent({
    props: { modelValue: String },
    emits: ['update:modelValue'],
    setup(props, { emit }) {
      return () =>
        h('textarea', {
          value: props.modelValue,
          onInput: (event: Event) => {
            if (event.target instanceof HTMLTextAreaElement) {
              emit('update:modelValue', event.target.value);
            }
          },
        });
    },
  }),
}));

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});
const fallback = { id: 31, name: 'C 11 With O2' };
const cpp17 = { id: 42, name: 'C++ 17' };
const cpp11 = { id: 56, name: 'C++ 11' };

let app: App | undefined;
let root: HTMLElement | undefined;
let disposeWorkspace: (() => void) | undefined;

function button(container: ParentNode, label: string) {
  const control = Array.from(container.querySelectorAll('button')).find(
    (item) => item.textContent?.trim() === label,
  );
  if (!control) throw new Error(`Missing button: ${label}`);
  return control;
}

async function mountSubmission(
  languages: readonly { id: number; name: string }[],
  open = true,
  extra?: { id?: number; title?: string; display_id?: string | null; contestId?: number },
) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: ProblemSubmission }],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'author',
    nickname: 'Author',
    password_initialized: true,
    roles: [],
    perms: [],
  };
  const workspace = createSubmissionWorkspace(auth);
  disposeWorkspace = workspace.dispose;
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    render: () => [
      h(Toast, { position: 'top-center' }),
      h(ProblemSubmission, {
        problem: {
          id: extra?.id ?? 9,
          title: extra?.title,
          display_id: extra?.display_id,
          languages,
        },
        contestId: extra?.contestId,
      }),
    ],
  })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth)
    .provide(submissionWorkspaceKey, workspace);
  const toast = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(container);
  if (open) {
    await vi.waitFor(() => expect(button(container, '提交解答').disabled).toBe(false));
    button(container, '提交解答').click();
  }
  return { page: container, toast, workspace };
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  disposeWorkspace?.();
  clearPreferredLanguage();
  vi.useRealTimers();
  fetchResponse.mockReset();
  vi.restoreAllMocks();
});

it.each([
  {
    name: 'legacy lower bound and equal-value upgrade',
    updates: [
      [null, 3, 5, '3 / 5'],
      [null, 3, 5, '3 / 5'],
      [3, 3, 5, '3 / 5'],
      [4, 3, 5, '4 / 5'],
    ] as const,
  },
  {
    name: 'existing completed count and merged legacy advance',
    updates: [
      [2, 1, 5, '2 / 5'],
      [2, 1, 5, '2 / 5'],
      [3, 3, 5, '3 / 5'],
    ] as const,
  },
  {
    name: 'missing total and explicit zero',
    updates: [
      [0, null, null, '0'],
      [null, 1, null, '1'],
    ] as const,
  },
])('shows testcase progress for $name', async ({ updates }) => {
  // The first two sequences match the status responses in part2_stats_and_progress.rs.
  vi.useFakeTimers();
  const statuses = vi.fn<() => SubmissionStatus>();
  for (const [completed_cases, passed_cases, total_cases] of updates) {
    statuses.mockReturnValueOnce({
      submit_id: 15,
      status: 7,
      updated_at: 1,
      completed_cases,
      passed_cases,
      total_cases,
    });
  }
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/system/feature-policy') {
      return Response.json({ code: 'OK', data: { allow_submission: true } });
    }
    if (pathname === '/api/submissions/15/status') {
      return Response.json({ code: 'OK', data: statuses() });
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });
  const { workspace } = await mountSubmission([cpp11], false);
  const draft = workspace.open(9);
  if (!draft) throw new Error('Missing authenticated submission draft');
  draft.result = { submit_id: 15, status: 7 };
  draft.resultOpen = true;
  for (const [index, [, , , display]] of updates.entries()) {
    if (index > 0) await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => {
      expect(statuses).toHaveBeenCalledTimes(index + 1);
      expect(editorDialog().textContent).toContain(`已运行 ${display} 个测试点`);
    });
  }
});

afterAll(() => vi.unstubAllGlobals());

it.each([
  {
    languages: [fallback, cpp17, cpp11],
    selected: 'C++',
    id: 56,
    labels: ['C With O2', 'C++ 17', 'C++'],
  },
  { languages: [fallback, cpp17], selected: 'C++ 17', id: 42, labels: ['C With O2', 'C++ 17'] },
  { languages: [fallback], selected: 'C With O2', id: 31, labels: ['C With O2'] },
])(
  'defaults to $selected and submits language ID $id',
  async ({ languages, selected, id, labels }) => {
    const submitted = vi.fn<(request: Request) => void>();
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      let data: unknown;
      if (pathname === '/api/system/feature-policy') {
        data = { allow_submission: true };
      } else if (pathname === '/api/submissions' && request.method === 'POST') {
        submitted(request);
        data = { submit_id: 15, status: 0 };
      } else {
        throw new Error(`Unexpected request: ${pathname}`);
      }
      return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
    });
    await mountSubmission(languages);
    const combobox = () => document.querySelector<HTMLElement>('#submission-language');
    await vi.waitFor(() => expect(combobox()?.textContent?.trim()).toBe(selected));
    combobox()?.click();
    await vi.waitFor(() => {
      expect(
        Array.from(document.querySelectorAll('[role="option"]'), (option) =>
          option.textContent?.trim(),
        ),
      ).toEqual(labels);
    });
    combobox()?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));

    const editor = document.querySelector<HTMLTextAreaElement>('[role="dialog"] textarea');
    if (!editor) throw new Error('Missing submission editor');
    editor.value = 'int main() {}';
    editor.dispatchEvent(new Event('input'));
    await vi.waitFor(() => expect(button(document, '提交代码').disabled).toBe(false));
    button(document, '提交代码').click();
    await vi.waitFor(() => expect(submitted).toHaveBeenCalledTimes(1));
    const body: unknown = await submitted.mock.calls[0]?.[0].json();
    expect(body).toMatchObject({ problem_id: 9, language_id: id, code: 'int main() {}' });
  },
);

function serveSubmission() {
  const submitted = vi.fn<(request: Request) => void>();
  let policyFails = false;
  fetchResponse.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url, 'http://localhost');
    if (pathname === '/api/system/feature-policy') {
      return policyFails
        ? Response.json({ code: 'UNAVAILABLE', message: 'offline' }, { status: 503 })
        : Response.json({ code: 'OK', data: { allow_submission: true } });
    }
    if (pathname === '/api/submissions' && request.method === 'POST') {
      submitted(request);
      return Response.json({ code: 'OK', data: { submit_id: 15, status: 0 } });
    }
    throw new Error(`Unexpected request: ${pathname}`);
  });
  return {
    submitted,
    setPolicyFailure: (failed: boolean) => {
      policyFails = failed;
    },
  };
}

function editorDialog() {
  const dialog = document.querySelector('[role="dialog"]');
  if (!dialog) throw new Error('Missing submission dialog');
  return dialog;
}

function editor() {
  const field = editorDialog().querySelector('textarea');
  if (!field) throw new Error('Missing submission editor');
  return field;
}

function typeCode(code: string) {
  const field = editor();
  field.value = code;
  field.dispatchEvent(new Event('input'));
}

const policyError = '暂时无法读取提交设置，请重试。';

it('retries an initial policy read failure on the problem page and submits without reloading', async () => {
  const { submitted, setPolicyFailure } = serveSubmission();
  setPolicyFailure(true);
  const { page, toast } = await mountSubmission([cpp11], false);
  await vi.waitFor(() => expect(button(page, '重试读取设置')).toBeDefined());
  expect(button(page, '提交解答').disabled).toBe(true);
  expect(document.querySelector('[role="dialog"]')).toBeNull();
  expect(toast).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ severity: 'error', summary: policyError }),
  );
  expect(page.textContent).not.toContain(policyError);

  setPolicyFailure(false);
  button(page, '重试读取设置').click();
  await vi.waitFor(() => expect(button(page, '提交解答').disabled).toBe(false));
  button(page, '提交解答').click();
  await vi.waitFor(editor);
  typeCode('int main() {}');
  await vi.waitFor(() => expect(button(editorDialog(), '提交代码').disabled).toBe(false));
  button(editorDialog(), '提交代码').click();
  await vi.waitFor(() => expect(submitted).toHaveBeenCalledTimes(1));
  expect(await submitted.mock.calls[0]?.[0].json()).toMatchObject({
    problem_id: 9,
    language_id: 56,
    code: 'int main() {}',
  });
  expect(toast.mock.calls.filter(([message]) => message.severity === 'error')).toHaveLength(1);
});

it('retries a failed policy refresh from the open editor and retains the code and selected language', async () => {
  const { submitted, setPolicyFailure } = serveSubmission();
  const { toast } = await mountSubmission([cpp11, cpp17]);
  const field = await vi.waitFor(editor);
  const dialog = editorDialog();
  const chooser = dialog.querySelector<HTMLElement>('#submission-language');
  if (!chooser) throw new Error('Missing language selector');
  chooser.click();
  const option = await vi.waitFor(() => {
    const element = document.querySelector('[role="option"][aria-label="C++ 17"]');
    if (!element) throw new Error('Missing language choice');
    return element;
  });
  option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
  await vi.waitFor(() => expect(chooser.textContent?.trim()).toBe('C++ 17'));
  const code = 'int main() { return 0; }';
  typeCode(code);
  await vi.waitFor(() => expect(button(dialog, '提交代码').disabled).toBe(false));

  setPolicyFailure(true);
  vi.spyOn(document, 'hidden', 'get').mockReturnValue(false);
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.waitFor(() => expect(button(dialog, '重试读取设置')).toBeDefined());
  expect(button(dialog, '提交代码').disabled).toBe(true);
  expect(toast).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ severity: 'error', summary: policyError }),
  );

  setPolicyFailure(false);
  button(dialog, '重试读取设置').click();
  await vi.waitFor(() => expect(button(dialog, '提交代码').disabled).toBe(false));
  expect(editor()).toBe(field);
  expect(editor().value).toBe(code);
  expect(chooser.textContent?.trim()).toBe('C++ 17');
  button(dialog, '提交代码').click();
  await vi.waitFor(() => expect(submitted).toHaveBeenCalledTimes(1));
  expect(await submitted.mock.calls[0]?.[0].json()).toMatchObject({
    problem_id: 9,
    language_id: 42,
    code,
  });
  expect(toast.mock.calls.filter(([message]) => message.severity === 'error')).toHaveLength(1);
});

it('filters languages by raw name via dynamic filter-fields and shows live metrics with clear action', async () => {
  serveSubmission();
  await mountSubmission([fallback, cpp17, cpp11]);
  const dialog = await vi.waitFor(editorDialog);
  expect(dialog.textContent).toContain('题目 #9');
  expect(dialog.textContent).toContain('0 行 · 0 B / 64 KiB');
  expect(button(dialog, '清空代码').disabled).toBe(true);

  typeCode('int a = 1;\n// 中文');
  await vi.waitFor(() => expect(dialog.textContent).toContain('2 行 · 20 B / 64 KiB'));
  expect(button(dialog, '清空代码').disabled).toBe(false);

  // Auto-scale units to KiB / MiB with up to 2 decimal places (no trailing zeros)
  typeCode('a'.repeat(1024));
  await vi.waitFor(() => expect(dialog.textContent).toContain('1 行 · 1 KiB / 64 KiB'));

  typeCode('a'.repeat(1536));
  await vi.waitFor(() => expect(dialog.textContent).toContain('1 行 · 1.5 KiB / 64 KiB'));

  typeCode(`${'a'.repeat(32)}\n`.repeat(81) + 'a'.repeat(38));
  await vi.waitFor(() => expect(dialog.textContent).toContain('82 行 · 2.65 KiB / 64 KiB'));

  typeCode('a'.repeat(1024 * 1024 + 512 * 1024));
  await vi.waitFor(() => expect(dialog.textContent).toContain('1 行 · 1.5 MiB / 64 KiB'));

  button(dialog, '清空代码').click();
  await vi.waitFor(() => {
    expect(editor().value).toBe('');
    expect(dialog.textContent).toContain('0 行 · 0 B / 64 KiB');
    expect(button(dialog, '清空代码').disabled).toBe(true);
  });

  // Open Select dropdown and filter by raw language `name` ('C++ 11' maps to label 'C++')
  const chooser = dialog.querySelector<HTMLElement>('#submission-language');
  if (!chooser) throw new Error('Missing Select combobox');
  chooser.click();
  const filterInput = await vi.waitFor(() => {
    const input = document.querySelector<HTMLInputElement>('.p-select-filter');
    if (!input) throw new Error('Missing Select filter input');
    return input;
  });
  filterInput.value = 'C++ 11';
  filterInput.dispatchEvent(new Event('input'));
  await vi.waitFor(() => {
    const options = Array.from(document.querySelectorAll('[role="option"]'), (el) =>
      el.textContent?.trim(),
    );
    expect(options).toEqual(['C++']);
  });
});

it('remembers chosen language in localStorage across mounts and preserves preference on fallback', async () => {
  serveSubmission();
  await mountSubmission([fallback, cpp17, cpp11]);
  const dialog = await vi.waitFor(editorDialog);
  const editorContainer = dialog.querySelector<HTMLElement>('.submission-code-editor');
  expect(editorContainer).not.toBeNull();
  expect(editorContainer?.getAttribute('style') ?? '').not.toContain('height: auto');

  const chooser = dialog.querySelector<HTMLElement>('#submission-language');
  chooser?.click();
  const cpp17Option = await vi.waitFor(() => {
    const opt = document.querySelector<HTMLElement>('[role="option"][aria-label="C++ 17"]');
    if (!opt) throw new Error('Missing C++ 17 option');
    return opt;
  });
  cpp17Option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
  await vi.waitFor(() => expect(chooser?.textContent?.trim()).toBe('C++ 17'));

  // Simulate full reload by unmounting and mounting fresh workspace/component.
  app?.unmount();
  root?.remove();
  disposeWorkspace?.();
  await mountSubmission([fallback, cpp17, cpp11]);
  await vi.waitFor(() =>
    expect(document.querySelector<HTMLElement>('#submission-language')?.textContent?.trim()).toBe(
      'C++ 17',
    ),
  );

  // Opening a problem that doesn't allow C++ 17 falls back without overwriting saved preference.
  app?.unmount();
  root?.remove();
  disposeWorkspace?.();
  await mountSubmission([fallback]);
  await vi.waitFor(() =>
    expect(document.querySelector<HTMLElement>('#submission-language')?.textContent?.trim()).toBe(
      'C With O2',
    ),
  );

  app?.unmount();
  root?.remove();
  disposeWorkspace?.();
  await mountSubmission([fallback, cpp17, cpp11]);
  await vi.waitFor(() =>
    expect(document.querySelector<HTMLElement>('#submission-language')?.textContent?.trim()).toBe(
      'C++ 17',
    ),
  );
});

it('displays the problem badge and truncated title in the submission dialog header for practice and contest problems', async () => {
  serveSubmission();
  await mountSubmission([cpp17], true, {
    id: 2522,
    display_id: '2522',
    title: '两数之和',
  });
  let dialog = await vi.waitFor(editorDialog);
  expect(dialog.textContent).toContain('代码提交');
  expect(dialog.textContent).toContain('题目 #2522');
  let titleEl = dialog.querySelector<HTMLElement>('[title="两数之和"]');
  expect(titleEl?.textContent?.trim()).toBe('两数之和');
  expect(titleEl?.className).toContain('truncate');

  app?.unmount();
  root?.remove();
  disposeWorkspace?.();

  await mountSubmission([cpp17], true, {
    id: 2522,
    display_id: 'A',
    title: '基于动态规划的超长竞赛题目标题',
    contestId: 12,
  });
  dialog = await vi.waitFor(editorDialog);
  expect(dialog.textContent).toContain('题目 A');
  titleEl = dialog.querySelector<HTMLElement>('[title="基于动态规划的超长竞赛题目标题"]');
  expect(titleEl?.textContent?.trim()).toBe('基于动态规划的超长竞赛题目标题');
  expect(titleEl?.className).toContain('truncate');
});
