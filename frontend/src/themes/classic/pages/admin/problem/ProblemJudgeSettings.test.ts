import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, defineComponent, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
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

const languages = [
  { id: 1, name: 'C++', is_spj: true, sort_order: 0 },
  { id: 2, name: 'C', is_spj: true, sort_order: 1 },
  { id: 3, name: 'Python', is_spj: false, sort_order: 2 },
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
  app = createApp(ProblemEdit, { type: 'create' })
    .use(router)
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
  await vi.waitFor(() => expect(page.textContent).toContain('请先编译当前判题代码。'));
  expect(saved).not.toHaveBeenCalled();
  button(page, '添加/编辑特殊判题代码').click();
  await vi.waitFor(() => expect(dialog().textContent).toContain('编译语言'));
  button(dialog(), '编译').click();
  await vi.waitFor(() => expect(dialog().textContent).toContain('编译成功'));
  expect(button(page, '保存').disabled).toBe(false);

  await selectLanguage('C');
  expect(dialog().textContent).not.toContain('编译成功');
  expect(page.textContent).toContain('请先编译当前判题代码。');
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
  expect(page.textContent).toContain('请先编译当前判题代码。');
  expect(saved).not.toHaveBeenCalled();

  button(dialog(), '编译').click();
  await vi.waitFor(() => expect(dialog().textContent).toContain('编译成功'));
  button(dialog(), '确认').click();
  await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).toBeNull());
  button(page, '保存').click();
  await vi.waitFor(() => expect(saved).toHaveBeenCalledTimes(1));
  const request = saved.mock.calls[0]?.[0];
  expect(await request?.json()).toMatchObject({
    judge_mode: 'spj',
    spj_language: 'C',
    spj_code: 'draft three',
  });
});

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
