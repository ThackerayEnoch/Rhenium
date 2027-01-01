import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, defineComponent, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';

type MarkdownItConfigFn = (
  parser: { set: (opts: Record<string, unknown>) => void; render: (src: string) => string },
  ctx: { editorId: string },
) => void;

const editorHarness = vi.hoisted(() => ({
  markdownItConfig: null as MarkdownItConfigFn | null,
  mountedEditors: [] as Array<{
    id: string;
    noKatex: boolean;
    noMermaid: boolean;
    noHighlight: boolean;
    noPrettier: boolean;
    noUploadImg: boolean;
  }>,
}));

vi.mock('md-editor-v3', () => ({
  config: vi.fn((options: { markdownItConfig?: MarkdownItConfigFn }) => {
    if (options.markdownItConfig) {
      editorHarness.markdownItConfig = options.markdownItConfig;
    }
  }),
  MdEditor: defineComponent({
    name: 'MdEditor',
    props: {
      id: { type: String, required: true },
      modelValue: { type: String, default: '' },
      noKatex: { type: Boolean, default: false },
      noMermaid: { type: Boolean, default: false },
      noHighlight: { type: Boolean, default: false },
      noPrettier: { type: Boolean, default: false },
      noUploadImg: { type: Boolean, default: false },
    },
    emits: ['update:modelValue'],
    setup(props, { emit }) {
      editorHarness.mountedEditors.push({
        id: props.id,
        noKatex: props.noKatex,
        noMermaid: props.noMermaid,
        noHighlight: props.noHighlight,
        noPrettier: props.noPrettier,
        noUploadImg: props.noUploadImg,
      });
      return () => {
        const defaultRender = (src: string) => `DEFAULT_UNREGISTERED:${src}`;
        const parser = { set: vi.fn(), render: defaultRender };
        editorHarness.markdownItConfig?.(parser, { editorId: props.id });
        const html = parser.render(props.modelValue);
        return h('div', { 'data-editor-id': props.id, 'data-no-katex': String(props.noKatex) }, [
          h('textarea', {
            'data-editor-input': props.id,
            value: props.modelValue,
            onInput: (event: Event) =>
              emit('update:modelValue', (event.target as HTMLTextAreaElement).value),
          }),
          h('div', {
            class: 'md-editor-preview',
            'data-editor-preview': props.id,
            innerHTML: html,
          }),
        ]);
      };
    },
  }),
}));

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

import NoticeList from './NoticeList.vue';

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  app = undefined;
  root?.remove();
  root = undefined;
  fetchResponse.mockReset();
  editorHarness.mountedEditors = [];
  vi.restoreAllMocks();
});
afterAll(() => vi.unstubAllGlobals());

function ok(data: unknown, status = 200) {
  return Response.json({ code: 'OK', data }, { status });
}

async function mountNoticeList() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/admin/notices', component: NoticeList }],
  });
  await router.push('/admin/notices');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 1,
    username: 'admin',
    nickname: '管理员',
    password_initialized: true,
    roles: [],
    perms: ['notice:manage'],
  };

  const page = document.createElement('div');
  root = page;
  document.body.append(page);

  app = createApp({ render: () => h(NoticeList) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  app.mount(page);
  return { page, unmount: () => app?.unmount() };
}

it('binds create and edit NoticeList MdEditor previews independently with no-katex, renders local KaTeX and fallback cleanly across dialog switches, and unregisters on unmount', async () => {
  fetchResponse.mockResolvedValueOnce(
    ok({
      items: [
        {
          id: 42,
          title: '比赛说明',
          content:
            '上限 $10^9$ 与 $\\sqrt{x}$ <svg onload="alert(1)"></svg> <script>alert(1)</script>\n\n$$GPA = \\begin{cases} 5 & S \\ge 95 \\\\ 5 - 0.1(95 - S) & 60 \\le S < 95 \\\\ 0 & 0 \\le S < 60 \\end{cases}$$',
          author: { id: 1, username: 'admin', nickname: '管理员' },
          created_at: '2027-01-01T00:00:00Z',
          updated_at: '2027-01-01T00:00:00Z',
        },
      ],
      total: 1,
      page: 1,
      page_size: 10,
    }),
  );

  const { page, unmount } = await mountNoticeList();
  await vi.waitFor(() => expect(page.textContent).toContain('比赛说明'));

  // 1. Open Create dialog and verify real preview binding for admin-notice-create-editor
  const createBtn = page.querySelector<HTMLButtonElement>('button[aria-label="新增通知"]');
  if (!createBtn) throw new Error('Missing 新增通知 button');
  createBtn.click();

  const createInput = await vi.waitFor(() => {
    const el = document.querySelector<HTMLTextAreaElement>(
      'textarea[data-editor-input="admin-notice-create-editor"]',
    );
    if (!el) throw new Error('Missing create editor input');
    return el;
  });
  createInput.value = '空间 $3\\times 10^7$\n$$O(n^2)$$\n<p style="position:fixed">bad</p>';
  createInput.dispatchEvent(new Event('input', { bubbles: true }));
  await nextTick();

  const createPreview = document.querySelector<HTMLElement>(
    '[data-editor-preview="admin-notice-create-editor"]',
  );
  expect(createPreview?.querySelectorAll('.katex')).toHaveLength(2);
  expect(createPreview?.querySelectorAll('.katex-display')).toHaveLength(1);
  expect(createPreview?.innerHTML).not.toContain('DEFAULT_UNREGISTERED');
  expect(createPreview?.querySelector('p[style]')).toBeNull();
  expect(createPreview?.textContent).toContain('<p style="position:fixed">bad</p>');
  expect(
    document
      .querySelector('[data-editor-id="admin-notice-create-editor"]')
      ?.getAttribute('data-no-katex'),
  ).toBe('true');

  // Close create dialog
  const cancelCreate = [...document.querySelectorAll<HTMLButtonElement>('button')].find(
    (btn) => btn.textContent?.trim() === '取消',
  );
  cancelCreate?.click();
  await nextTick();

  // 2. Open Edit dialog and verify real preview binding for admin-notice-edit-editor
  const editBtn = page.querySelector<HTMLButtonElement>('button .pi-pencil')?.closest('button');
  if (!editBtn) throw new Error('Missing edit button');
  editBtn.click();

  const editPreview = await vi.waitFor(() => {
    const el = document.querySelector<HTMLElement>(
      '[data-editor-preview="admin-notice-edit-editor"]',
    );
    if (!el) throw new Error('Missing edit editor preview');
    return el;
  });
  expect(editPreview.querySelectorAll('.katex')).toHaveLength(3);
  expect(editPreview.querySelectorAll('.math-fallback')).toHaveLength(0);
  expect(editPreview.querySelectorAll('.katex svg path')).toHaveLength(3);
  // Raw user <svg> outside .katex must be escaped, never rendered as an SVG element
  for (const svg of editPreview.querySelectorAll('svg')) {
    expect(svg.closest('.katex')).not.toBeNull();
  }
  expect(editPreview.querySelector('math, script')).toBeNull();
  expect(editPreview.textContent).toContain('<svg onload="alert(1)"></svg>');
  expect(editPreview.innerHTML).not.toContain('DEFAULT_UNREGISTERED');
  // Must not cross-contaminate with create editor content
  expect(editPreview.textContent).not.toContain('空间');
  expect(
    document
      .querySelector('[data-editor-id="admin-notice-edit-editor"]')
      ?.getAttribute('data-no-katex'),
  ).toBe('true');

  expect(editorHarness.mountedEditors).toEqual(
    expect.arrayContaining([
      expect.objectContaining({
        id: 'admin-notice-create-editor',
        noKatex: true,
        noMermaid: true,
        noHighlight: true,
        noPrettier: true,
        noUploadImg: true,
      }),
      expect.objectContaining({
        id: 'admin-notice-edit-editor',
        noKatex: true,
        noMermaid: true,
        noHighlight: true,
        noPrettier: true,
        noUploadImg: true,
      }),
    ]),
  );

  // 3. Unmount NoticeList -> both preview IDs MUST unregister cleanly via onScopeDispose
  unmount();
  await nextTick();

  for (const id of ['admin-notice-create-editor', 'admin-notice-edit-editor']) {
    const fallbackRender = (src: string) => `UNREGISTERED:${src}`;
    const parser = { set: vi.fn(), render: fallbackRender };
    editorHarness.markdownItConfig?.(parser, { editorId: id });
    expect(parser.render('$10^9$')).toBe('UNREGISTERED:$10^9$');
  }
});
