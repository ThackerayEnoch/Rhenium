import { apiClient } from '@/api/client';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import ConfirmationService from 'primevue/confirmationservice';
import ProblemTestCase from './ProblemTestCase.vue';

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  reorder: vi.fn(),
  replace: vi.fn(),
  preview: vi.fn(),
  create: vi.fn(),
}));
vi.mock('@/features/admin/problemApi', async (original) => ({
  ...(await original<typeof import('@/features/admin/problemApi')>()),
  listTestcases: mocks.list,
  reorderTestcases: mocks.reorder,
  replaceTestcaseFiles: mocks.replace,
  getTestcase: mocks.preview,
  createTestcase: mocks.create,
}));
vi.mock('@/features/auth/injection', () => ({ useAuthSession: () => ({ state: {} }) }));

const rows = [10, 2, 1].map((id, sort_order) => ({
  id,
  problem_id: 1,
  sort_order,
  is_enabled: true,
  input_file: `${id}.in`,
  output_file: `${id}.out`,
  input_size_bytes: 1,
  output_size_bytes: 1,
  created_at: '',
  updated_at: '',
}));

let app: App | undefined;
let root: HTMLDivElement;
beforeEach(() => {
  vi.resetAllMocks();
  mocks.list.mockResolvedValue(rows);
  mocks.replace.mockResolvedValue(rows[0]);
  mocks.preview.mockResolvedValue({
    ...rows[0],
    input_content: '预览输入',
    output_content: '预览输出',
  });
  root = document.createElement('div');
  document.body.append(root);
});
afterEach(() => {
  app?.unmount();
  app = undefined;
  root.remove();
});

async function mount() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/testcases/:problemId', component: ProblemTestCase }],
  });
  await router.push('/testcases/1');
  app = createApp(ProblemTestCase)
    .use(PrimeVue)
    .use(ToastService)
    .use(ConfirmationService)
    .use(router);
  app.mount(root);
  await vi.waitFor(() => expect(root.querySelectorAll('tbody tr')).toHaveLength(3));
}

function button(label: string, container: ParentNode = document) {
  return [...container.querySelectorAll<HTMLButtonElement>('button')].find(
    (element) =>
      element.getAttribute('aria-label') === label || element.textContent?.trim() === label,
  );
}

function selectFile(input: HTMLInputElement, file: File) {
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  input.dispatchEvent(new Event('change', { bubbles: true }));
}

it('renders no OI columns and opens the create, edit and upload dialogs', async () => {
  await mount();
  expect([...root.querySelectorAll('th')].map((cell) => cell.textContent?.trim())).not.toContain(
    '分数',
  );
  expect([...root.querySelectorAll('th')].map((cell) => cell.textContent?.trim())).not.toContain(
    '子任务',
  );

  button('创建测试点', root)?.click();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('新建测试点'),
  );
  button('取消')?.click();
  await nextTick();
  button('编辑测试点', root)?.click();
  await vi.waitFor(() =>
    expect(document.querySelector<HTMLTextAreaElement>('#input-text')?.value).toBe('预览输入'),
  );
  button('取消')?.click();
  await nextTick();
  button('上传测试点', root)?.click();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"] .p-fileupload')).toBeTruthy(),
  );
});

it.each([false, true])(
  'uses PrimeVue file replacement with clear and optional output (%s)',
  async (both) => {
    await mount();
    button('替换文件', root)?.click();
    await vi.waitFor(() =>
      expect(document.querySelectorAll('[role="dialog"] .p-fileupload-basic')).toHaveLength(2),
    );
    const [input, output] = document.querySelectorAll<HTMLInputElement>(
      '[role="dialog"] .p-fileupload-basic input',
    );
    const inputFile = new File(['test'], 'new.in');
    const outputFile = new File(['test'], 'new.out');

    selectFile(input!, inputFile);
    await nextTick();
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('new.in');
    button('清空输入文件')?.click();
    await nextTick();
    expect(button('确认')?.disabled).toBe(true);
    selectFile(input!, inputFile);
    if (both) selectFile(output!, outputFile);
    await nextTick();
    button('确认')?.click();
    await vi.waitFor(() =>
      expect(mocks.replace).toHaveBeenCalledWith(
        1,
        10,
        inputFile,
        both ? outputFile : null,
        apiClient,
      ),
    );
  },
);

it('uses the same complete permutation endpoint for button controls and natural sort', async () => {
  mocks.reorder.mockImplementation(async (_id: number, body: { case_ids: number[] }) =>
    body.case_ids.map((id, index) => ({ ...rows.find((row) => row.id === id), sort_order: index })),
  );
  await mount();
  button('下移', root)?.click();
  await vi.waitFor(() => expect(root.querySelector('tbody tr')?.textContent).toContain('2.in'));
  expect(mocks.reorder).toHaveBeenLastCalledWith(1, { case_ids: [2, 10, 1] }, apiClient);

  const middle = root.querySelectorAll('tbody tr')[1]!;
  button('上移', middle)?.click();
  await vi.waitFor(() => expect(root.querySelector('tbody tr')?.textContent).toContain('10.in'));
  expect(mocks.reorder).toHaveBeenLastCalledWith(1, { case_ids: [10, 2, 1] }, apiClient);

  button('按名称自然排序', root)?.click();
  await vi.waitFor(() => expect(root.querySelector('tbody tr')?.textContent).toContain('1.in'));
  expect(mocks.reorder).toHaveBeenLastCalledWith(1, { case_ids: [1, 2, 10] }, apiClient);
});

it('locks order-dependent actions until retry reads the committed order without repeating the PUT', async () => {
  const committed = [rows[1]!, rows[0]!].map((row, sort_order) => ({ ...row, sort_order }));
  mocks.list
    .mockResolvedValueOnce(rows)
    .mockRejectedValueOnce(new Error('automatic GET failed'))
    .mockResolvedValueOnce(committed);
  mocks.reorder.mockRejectedValueOnce(new Error('PUT response dropped'));
  await mount();

  button('下移', root)!.click();
  await vi.waitFor(() => expect(button('重试刷新', root)?.disabled).toBe(false));
  for (const label of ['创建测试点', '上传测试点', '按名称自然排序']) {
    expect(button(label, root)?.disabled).toBe(true);
    button(label, root)!.click();
  }
  expect(root.querySelector('[data-pc-section="reorderablerowhandle"]')).toBeNull();
  expect(button('上移', root)).toBeUndefined();
  expect(button('下移', root)).toBeUndefined();
  expect(document.querySelector('[role="dialog"]')).toBeNull();
  expect(mocks.create).not.toHaveBeenCalled();
  expect(mocks.list).toHaveBeenCalledTimes(2);
  expect(mocks.reorder).toHaveBeenCalledExactlyOnceWith(1, { case_ids: [2, 10, 1] }, apiClient);

  button('重试刷新', root)!.click();
  await vi.waitFor(() => expect(button('创建测试点', root)?.disabled).toBe(false));
  expect(button('上传测试点', root)?.disabled).toBe(false);
  expect(button('按名称自然排序', root)?.disabled).toBe(false);
  expect(button('下移', root)?.disabled).toBe(false);
  expect(mocks.list).toHaveBeenCalledTimes(3);
  expect(mocks.reorder).toHaveBeenCalledOnce();
  button('创建测试点', root)!.click();
  await vi.waitFor(() =>
    expect(document.querySelector<HTMLInputElement>('#testcase-sort')?.value).toBe('2'),
  );
});

it('blocks an already open create dialog during refresh and updates its default from the new list', async () => {
  await mount();
  button('创建测试点', root)!.click();
  const sortInput = () => document.querySelector<HTMLInputElement>('#testcase-sort');
  await vi.waitFor(() => expect(sortInput()?.value).toBe('3'));

  let failRefresh!: (reason: Error) => void;
  mocks.list.mockReturnValueOnce(
    new Promise<typeof rows>((_, reject) => {
      failRefresh = reject;
    }),
  );
  button('刷新', root)!.click();
  await vi.waitFor(() => expect(button('保存')?.disabled).toBe(true));
  expect(button('创建测试点', root)?.disabled).toBe(true);
  expect(button('上传测试点', root)?.disabled).toBe(true);
  expect(button('按名称自然排序', root)?.disabled).toBe(true);
  button('保存')!.click();
  expect(mocks.create).not.toHaveBeenCalled();

  failRefresh(new Error('GET failed while the dialog was open'));
  await vi.waitFor(() => expect(button('重试刷新', root)?.disabled).toBe(false));
  expect(sortInput()?.value).toBe('');
  expect(button('保存')?.disabled).toBe(true);

  mocks.list.mockResolvedValueOnce([{ ...rows[0]!, sort_order: 9 }]);
  button('重试刷新', root)!.click();
  await vi.waitFor(() => expect(sortInput()?.value).toBe('10'));
  expect(button('保存')?.disabled).toBe(false);
});
