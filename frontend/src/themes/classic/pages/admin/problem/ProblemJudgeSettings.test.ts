import Toast from 'primevue/toast';
import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, defineComponent, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { Language } from '@/features/submissions/api';
import ProblemEdit from './ProblemEdit.vue';

vi.mock('md-editor-v3', () => ({ MdEditor: { render: () => null }, config: vi.fn() }));
vi.mock('vue-codemirror6', () => ({
  default: defineComponent({
    props: { modelValue: String },
    emits: ['update:modelValue'],
    setup(props, { emit }) {
      return () =>
        h('textarea', {
          'aria-label': '判题代码',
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

const languages: Language[] = [
  { id: 1, name: 'C++ 11', description: '编译标准 C++11', is_spj: true, sort_order: 0 },
  { id: 2, name: 'C++ 11 With O2', is_spj: true, sort_order: 1 },
  { id: 3, name: 'C++ 17', is_spj: true, sort_order: 2 },
  { id: 4, name: 'Python 3', is_spj: false, sort_order: 3 },
];
let app: App | undefined;
let root: HTMLElement | undefined;

function response(data: unknown) {
  return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
}

function button(container: ParentNode, name: string) {
  const control = Array.from(container.querySelectorAll('button')).find(
    (item) => item.textContent?.trim() === name,
  );
  if (!control) throw new Error(`Missing button: ${name}`);
  return control;
}

function dialog() {
  const element = document.querySelector<HTMLElement>('[role="dialog"]');
  if (!element) throw new Error('Missing checker dialog');
  return element;
}

function editCode(value: string) {
  const input = dialog().querySelector<HTMLTextAreaElement>('[aria-label="判题代码"]');
  if (!input) throw new Error('Missing checker editor');
  input.value = value;
  input.dispatchEvent(new Event('input'));
}

async function selectLanguage(name: string) {
  dialog().querySelector<HTMLElement>('[aria-label="编译语言"]')?.click();
  await vi.waitFor(() => {
    expect(document.querySelector(`[role="option"][aria-label="${name}"]`)).not.toBeNull();
  });
  document
    .querySelector(`[role="option"][aria-label="${name}"]`)
    ?.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
  await nextTick();
}

async function mountEditor(permissions = ['problem:update', 'problem:create']) {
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
    perms: permissions,
  };
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp({
    render: () => [
      h(Toast, { position: 'top-center', closeButtonProps: { autofocus: false } }),
      h(ProblemEdit, { type: 'create' }),
    ],
  })
    .use(router)
    .use(ToastService)
    .use(PrimeVue)
    .provide(authSessionKey, session);
  app.mount(container);
  const title = container.querySelector<HTMLInputElement>('#problem-title');
  if (!title) throw new Error('Missing title input');
  title.value = '测试题目';
  title.dispatchEvent(new Event('input'));
  await vi.waitFor(() => expect(button(container, '保存').disabled).toBe(false));
  return container;
}

async function openChecker(page: HTMLElement, mode: 'spj' | 'interactive') {
  const advanced = button(page, '高级设置');
  expect(advanced.getAttribute('aria-expanded')).toBe('false');
  advanced.click();
  await nextTick();
  const modeId = mode === 'spj' ? '#judgeMode2' : '#judgeMode3';
  page.querySelector<HTMLInputElement>(modeId)?.click();
  await nextTick();
  button(page, mode === 'spj' ? '添加/编辑特殊判题代码' : '添加/编辑交互判题代码').click();
  await vi.waitFor(() => expect(dialog().textContent).toContain('编译语言'));
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

it('labels the allowed problem language checkbox and shows its original description', async () => {
  fetchResponse.mockImplementation(async (request) =>
    response(request.url.endsWith('/api/languages') ? languages : []),
  );
  const page = await mountEditor();
  const label = await vi.waitFor(() => {
    const element = page.querySelector('#problem-language_ids label[for="1"]');
    if (!element) throw new Error('Missing language label');
    return element;
  });
  label.dispatchEvent(new MouseEvent('mouseenter'));
  await vi.waitFor(() =>
    expect(document.querySelector('[role="tooltip"]')?.textContent).toBe('编译标准 C++11'),
  );
  label.dispatchEvent(new MouseEvent('mouseleave'));
  expect(label.textContent?.trim()).toBe('C++');
});

it('updates the parent draft and save button from the compile dialog while ignoring late output', async () => {
  let releaseCompile: ((result: Response) => void) | undefined;
  const pending = new Promise<Response>((resolve) => {
    releaseCompile = resolve;
  });
  const compile = vi
    .fn<(request: Request) => Promise<Response>>()
    .mockResolvedValueOnce(response({ ok: true }))
    .mockResolvedValueOnce(response({ ok: false, compile_output: 'error: invalid checker' }))
    .mockReturnValueOnce(pending)
    .mockResolvedValueOnce(response({ ok: true }));
  const saved = vi
    .fn<(request: Request) => Promise<Response>>()
    .mockResolvedValue(response({ id: 7 }));
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url, 'http://localhost').pathname;
    if (path === '/api/admin/problems/compile-spj') return compile(request);
    if (path === '/api/admin/problems' && request.method === 'POST') return saved(request);
    return response(path === '/api/languages' ? languages : []);
  });
  const page = await mountEditor();
  await openChecker(page, 'spj');
  editCode('draft one');
  await selectLanguage('C++');
  button(dialog(), '确认').click();
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());
  button(page, '保存').click();
  await vi.waitFor(() =>
    expect(document.querySelector('.p-toast-top-center')?.textContent).toContain(
      '请先编译当前判题代码。',
    ),
  );
  expect(saved).not.toHaveBeenCalled();
  button(page, '添加/编辑特殊判题代码').click();
  await vi.waitFor(() => expect(dialog().textContent).toContain('编译语言'));
  button(dialog(), '编译').click();
  await vi.waitFor(() =>
    expect(document.querySelector('.p-toast-top-center')?.textContent).toContain('编译成功'),
  );
  const started = Date.now();
  expect(button(page, '保存').disabled).toBe(false);

  await selectLanguage('C++ With O2');
  expect(dialog().textContent).not.toContain('编译成功');
  expect(saved).not.toHaveBeenCalled();
  button(dialog(), '编译').click();
  await vi.waitFor(() => expect(dialog().textContent).toContain('error: invalid checker'));
  editCode('draft two');
  await nextTick();
  expect(dialog().textContent).not.toContain('error: invalid checker');
  button(dialog(), '编译').click();
  await vi.waitFor(() => expect(button(dialog(), '确认').disabled).toBe(true));
  expect(button(page, '保存').disabled).toBe(true);
  editCode('draft three');
  releaseCompile?.(response({ ok: true }));
  await vi.waitFor(() => expect(button(dialog(), '确认').disabled).toBe(false));
  expect(dialog().textContent).not.toContain('编译成功');
  expect(saved).not.toHaveBeenCalled();

  const firstSuccess = Array.from(document.querySelectorAll('.p-toast [role="alert"]')).find(
    (toast) => toast.textContent?.includes('编译成功'),
  );
  expect(firstSuccess).toBeDefined();
  await vi.waitFor(() => expect(Date.now() - started).toBeGreaterThan(500));
  button(dialog(), '编译').click();
  await vi.waitFor(() => {
    expect(compile).toHaveBeenCalledTimes(4);
    expect(
      Array.from(document.querySelectorAll('.p-toast [role="alert"]')).filter((toast) =>
        toast.textContent?.includes('编译成功'),
      ),
    ).toHaveLength(2);
    expect(button(dialog(), '确认').disabled).toBe(false);
  });
  button(dialog(), '确认').click();
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());
  button(page, '保存').click();
  await vi.waitFor(() => expect(saved).toHaveBeenCalledTimes(1));
  const request = saved.mock.calls[0]?.[0];
  const body: unknown = await request?.json();
  expect(body).toMatchObject({
    judge_mode: 'spj',
    spj_language: 'C++ 11 With O2',
    spj_code: 'draft three',
  });
});

it.each([
  { mode: 'spj', label: 'C++', canonical: 'C++ 11' },
  { mode: 'spj', label: 'C++ With O2', canonical: 'C++ 11 With O2' },
  { mode: 'spj', label: 'C++ 17', canonical: 'C++ 17' },
  { mode: 'interactive', label: 'C++', canonical: 'C++ 11' },
  { mode: 'interactive', label: 'C++ With O2', canonical: 'C++ 11 With O2' },
  { mode: 'interactive', label: 'C++ 17', canonical: 'C++ 17' },
] satisfies { mode: 'spj' | 'interactive'; label: string; canonical: string }[])(
  'compiles and saves $canonical in $mode mode when selecting $label',
  async ({ mode, label, canonical }) => {
    const checker = 'int main() {}';
    const compiled = vi.fn<(request: Request) => void>();
    const saved = vi.fn<(request: Request) => void>();
    fetchResponse.mockImplementation(async (request) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === `/api/admin/problems/compile-${mode}`) {
        compiled(request);
        return response({ ok: true });
      }
      if (pathname === '/api/admin/problems' && request.method === 'POST') {
        saved(request);
        return response({ id: 7 });
      }
      return response(pathname === '/api/languages' ? languages : []);
    });
    const page = await mountEditor();
    await openChecker(page, mode);
    editCode(checker);
    await nextTick();
    if (canonical !== 'C++ 11') await selectLanguage(label);
    expect(dialog().querySelector('[aria-label="编译语言"]')?.textContent?.trim()).toBe(label);
    button(dialog(), '编译').click();
    await vi.waitFor(() =>
      expect(document.querySelector('.p-toast-top-center')?.textContent).toContain('编译成功'),
    );
    expect(compiled).toHaveBeenCalledTimes(1);
    const compileBody: unknown = await compiled.mock.calls[0]?.[0].json();
    expect(compileBody).toEqual({ code: checker, language: canonical });

    button(dialog(), '确认').click();
    await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());
    button(page, '保存').click();
    await vi.waitFor(() => expect(saved).toHaveBeenCalledTimes(1));
    const saveBody: unknown = await saved.mock.calls[0]?.[0].json();
    expect(saveBody).toMatchObject({
      judge_mode: mode,
      spj_code: checker,
      spj_language: canonical,
    });
  },
);

it('keeps the interactive editor available without exposing compilation to an editor who lacks permission', async () => {
  fetchResponse.mockImplementation(async (request) =>
    response(request.url.endsWith('/api/languages') ? languages : []),
  );
  const page = await mountEditor(['problem:create']);
  await openChecker(page, 'interactive');
  expect(dialog().textContent).toContain('编辑交互判题代码');
  expect(
    Array.from(dialog().querySelectorAll('button')).some(
      (control) => control.textContent?.trim() === '编译',
    ),
  ).toBe(false);
  expect(button(dialog(), '确认').disabled).toBe(false);
});

it('opens the advanced section and focuses a rejected stack limit with one toast', async () => {
  fetchResponse.mockImplementation(async (request) =>
    response(request.url.endsWith('/api/languages') ? languages : []),
  );
  const page = await mountEditor();
  button(page, '高级设置').click();
  await nextTick();
  const field = page.querySelector<HTMLInputElement>('#problem-stack_limit_mb');
  if (!field) throw new Error('Missing stack limit');
  field.focus();
  field.value = '15';
  field.dispatchEvent(new Event('blur'));
  await nextTick();
  button(page, '高级设置').click();
  await nextTick();
  button(page, '保存').click();
  await vi.waitFor(() => {
    expect(button(page, '高级设置').getAttribute('aria-expanded')).toBe('true');
    expect(document.activeElement).toBe(field);
    const errors = document.querySelectorAll('.p-toast-top-center [role="alert"]');
    expect(errors).toHaveLength(1);
    expect(errors[0]?.textContent).toContain('栈限制必须是 16 至 2048 MiB 的整数。');
  });
});
