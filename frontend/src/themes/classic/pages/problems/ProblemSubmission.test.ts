import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, defineComponent, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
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
    emits: ['update:modelValue'],
    setup(_, { emit }) {
      return () =>
        h('textarea', {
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

async function mountSubmission(languages: readonly { id: number; name: string }[]) {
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
  app = createApp(ProblemSubmission, { problem: { id: 9, languages } })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth)
    .provide(submissionWorkspaceKey, workspace);
  app.mount(container);
  await vi.waitFor(() => expect(button(container, '提交解答').disabled).toBe(false));
  button(container, '提交解答').click();
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  disposeWorkspace?.();
  fetchResponse.mockReset();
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
