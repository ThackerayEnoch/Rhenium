import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, defineComponent, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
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

async function mountSubmission(languages: readonly { id: number; name: string }[], open = true) {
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
      h(ProblemSubmission, { problem: { id: 9, languages } }),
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
  return { page: container, toast };
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  disposeWorkspace?.();
  fetchResponse.mockReset();
  vi.restoreAllMocks();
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
