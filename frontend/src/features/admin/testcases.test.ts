import { apiClient, type ApiClient } from '@/api/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createApp, effectScope, ref, type EffectScope } from 'vue';
import { ApiError } from '@/api/errors';
import type { Testcase } from './problemApi';
import { naturalCompare, useTestcases } from './testcases';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((success, failure) => {
    resolve = success;
    reject = failure;
  });
  return { promise, resolve, reject };
}

const mocks = vi.hoisted(() => ({
  list: vi.fn<(id: number, client: ApiClient) => Promise<Testcase[]>>(),
  reorder: vi.fn(),
  create: vi.fn(),
  update: vi.fn(),
  preview: vi.fn(),
  success: vi.fn(),
  warn: vi.fn(),
  error: vi.fn(),
}));
vi.mock('./problemApi', async (original) => ({
  ...(await original<typeof import('./problemApi')>()),
  listTestcases: mocks.list,
  reorderTestcases: mocks.reorder,
  createTestcase: mocks.create,
  updateTestcase: mocks.update,
  getTestcase: mocks.preview,
}));
vi.mock('@/shared/notify', () => ({ useNotify: () => mocks }));
vi.mock('@/features/auth/injection', () => ({ useAuthSession: () => ({ state: {} }) }));
vi.mock('vue-router', () => ({ useRoute: () => ({}), useRouter: () => ({}) }));

function cases(problem: number, ids: number[]): Testcase[] {
  return ids.map((id, sort_order) => ({
    id,
    problem_id: problem,
    sort_order,
    is_enabled: true,
    input_file: `${id}.in`,
    output_file: `${id}.out`,
    input_size_bytes: 1,
    output_size_bytes: 1,
    created_at: '',
    updated_at: '',
  }));
}

let scope: EffectScope;
beforeEach(() => {
  scope = effectScope();
  vi.resetAllMocks();
});
afterEach(() => scope.stop());

async function mount(initialCount = 2) {
  const problem = ref(1);
  const app = createApp({ render: () => null });
  const manager = app.runWithContext(() => scope.run(() => useTestcases(problem)));
  if (!manager) throw new Error('Testcase manager failed to initialize');
  await vi.waitFor(() => expect(manager.request.data.value).toHaveLength(initialCount));
  return { problem, manager };
}

describe('testcase order', () => {
  it('lets the second problem reorder independently and ignores the first problem’s failure', async () => {
    const previous = deferred<Testcase[]>();
    const current = cases(2, [30, 20]);
    mocks.list.mockImplementation(async (id) =>
      id === 1 ? cases(1, [10, 1]) : cases(2, [20, 30]),
    );
    mocks.reorder.mockReturnValueOnce(previous.promise).mockResolvedValueOnce(current);
    const { problem, manager } = await mount();

    const earlier = manager.reorder([1, 10]);
    problem.value = 2;
    expect(manager.rows.value).toEqual([]);
    expect(manager.reordering.value).toBe(false);
    await vi.waitFor(() => expect(manager.rows.value[0]?.id).toBe(20));
    await manager.reorder([30, 20]);
    previous.reject(new Error('old PUT failed'));
    await earlier;

    expect(manager.rows.value).toEqual(current);
    expect(mocks.list.mock.calls).toEqual([
      [1, apiClient],
      [2, apiClient],
    ]);
    expect(mocks.warn).not.toHaveBeenCalled();
    expect(mocks.error).not.toHaveBeenCalled();
  });

  it('keeps the second visit to A isolated from both an old A write and a slow B read', async () => {
    const oldA = deferred<Testcase[]>();
    const oldB = deferred<Testcase[]>();
    const revisited = cases(1, [4, 2]);
    mocks.list
      .mockResolvedValueOnce(cases(1, [10, 1]))
      .mockReturnValueOnce(oldB.promise)
      .mockResolvedValueOnce(revisited);
    mocks.reorder.mockReturnValueOnce(oldA.promise);
    const { problem, manager } = await mount();

    const earlier = manager.reorder([1, 10]);
    problem.value = 2;
    problem.value = 1;
    await vi.waitFor(() => expect(manager.rows.value).toEqual(revisited));
    manager.selected.value = [revisited[1]!];
    oldB.reject(new ApiError(403, 'PERM_FORBIDDEN'));
    oldA.resolve(cases(1, [1, 10]));
    await earlier;

    expect(manager.rows.value).toEqual(revisited);
    expect(manager.selected.value).toEqual([revisited[1]]);
    expect(mocks.success).not.toHaveBeenCalled();
    expect(mocks.error).not.toHaveBeenCalled();
  });

  it('blocks reorder during refresh, rejects duplicate submissions and ignores a superseded GET', async () => {
    const earlier = deferred<Testcase[]>();
    const write = deferred<Testcase[]>();
    const initial = cases(1, [10, 1]);
    const ordered = cases(1, [1, 10]);
    mocks.list
      .mockResolvedValueOnce(initial)
      .mockReturnValueOnce(earlier.promise)
      .mockResolvedValueOnce(initial);
    mocks.reorder.mockReturnValueOnce(write.promise);
    const { manager } = await mount();

    manager.selected.value = [initial[0]!];
    const refresh = manager.refresh();
    expect(manager.orderReady.value).toBe(false);
    await manager.reorder([1, 10]);
    expect(mocks.reorder).not.toHaveBeenCalled();
    await manager.refresh();
    const reorder = manager.reorder([1, 10]);
    expect(manager.orderReady.value).toBe(false);
    await manager.reorder([1, 10]);
    expect(mocks.reorder.mock.calls).toEqual([[1, { case_ids: [1, 10] }, apiClient]]);
    write.resolve(ordered);
    await reorder;
    earlier.resolve(initial);
    await refresh;

    expect(manager.rows.value).toEqual(ordered);
    expect(manager.selected.value).toEqual([ordered[1]]);
  });

  it.each([
    new Error('response lost'),
    new ApiError(408, 'TIMEOUT'),
    new ApiError(500, 'INTERNAL'),
  ])('refreshes an uncertain reorder without resending it (%s)', async (reason) => {
    const committed = cases(1, [1, 10]);
    mocks.list.mockResolvedValueOnce(cases(1, [10, 1])).mockResolvedValueOnce(committed);
    mocks.reorder.mockRejectedValueOnce(reason);
    const { manager } = await mount();

    await manager.reorder([1, 10]);
    expect(manager.rows.value).toEqual(committed);
    expect(manager.reorderNeedsRefresh.value).toBe(false);
    expect(manager.canReorder.value).toBe(true);
    expect(mocks.reorder).toHaveBeenCalledOnce();
    expect(mocks.list).toHaveBeenCalledTimes(2);
    expect(mocks.warn).toHaveBeenCalledWith(expect.stringContaining('未确认'));
    expect(mocks.success).not.toHaveBeenCalled();
  });

  it('keeps ordering locked when the authoritative read fails and resumes on explicit refresh', async () => {
    const initial = cases(1, [10, 1]);
    mocks.list
      .mockResolvedValueOnce(initial)
      .mockRejectedValueOnce(new Error('GET still offline'))
      .mockResolvedValueOnce(cases(1, [1, 10]))
      .mockResolvedValueOnce(cases(1, [1, 10, 2, 12]));
    mocks.reorder.mockRejectedValueOnce(new Error('PUT response dropped'));
    mocks.preview.mockResolvedValue({ ...initial[0], input_content: '', output_content: '' });
    const { manager } = await mount();
    await manager.edit(initial[0]!);
    const files = ['12.in', '2.out', '12.out', '2.in'].map((name) => new File(['case'], name));

    await manager.reorder([1, 10]);
    expect(manager.reorderNeedsRefresh.value).toBe(true);
    expect(manager.request.error.value).toBeTruthy();
    expect(manager.orderReady.value).toBe(false);
    expect(manager.canReorder.value).toBe(false);
    expect(manager.busy.value).toBe(false);
    expect(await manager.saveNew('in', 'out', 0, true)).toBe(false);
    expect(await manager.upload(files, 'normal')).toBe(false);
    expect(await manager.saveUpdate({ sort_order: 1 })).toBe(false);
    expect(await manager.reorder([1, 10])).toBe(false);
    await manager.moveCase(0, 1);
    await manager.sortNaturally();
    expect(mocks.create).not.toHaveBeenCalled();
    expect(mocks.update).not.toHaveBeenCalled();
    expect(mocks.reorder).toHaveBeenCalledOnce();

    await manager.refresh();
    expect(manager.rows.value.map(({ id, sort_order }) => [id, sort_order])).toEqual([
      [1, 0],
      [10, 1],
    ]);
    expect(manager.orderReady.value).toBe(true);
    expect(manager.canReorder.value).toBe(true);
    expect(manager.nextSortOrder()).toBe(2);
    expect(mocks.reorder).toHaveBeenCalledOnce();

    await manager.upload(files, 'normal');
    expect(mocks.create.mock.calls.map(([, body]) => [body.input_file, body.sort_order])).toEqual([
      ['2.in', 2],
      ['12.in', 3],
    ]);
    expect(mocks.reorder).toHaveBeenCalledOnce();
    expect(manager.orderReady.value).toBe(true);
  });

  it('accepts an authoritative empty list and creates the first testcase at sort order zero', async () => {
    mocks.list.mockResolvedValue([]);
    const { manager } = await mount(0);
    expect(manager.orderReady.value).toBe(true);
    expect(manager.canReorder.value).toBe(false);
    expect(manager.nextSortOrder()).toBe(0);

    expect(await manager.saveNew('in', 'out', manager.nextSortOrder(), true)).toBe(true);
    expect(mocks.create).toHaveBeenCalledOnce();
    expect(mocks.create).toHaveBeenCalledWith(
      1,
      {
        input_content: 'in',
        output_content: 'out',
        sort_order: 0,
        is_enabled: true,
      },
      apiClient,
    );
  });

  it('reports a definite rejection and rereads server order', async () => {
    const initial = cases(1, [10, 1]);
    mocks.list.mockResolvedValue(initial);
    mocks.reorder.mockRejectedValueOnce(new ApiError(400, 'PROBLEM_TESTCASE_INVALID'));
    const { manager } = await mount();

    await manager.reorder([1, 10]);
    expect(manager.rows.value).toEqual(initial);
    expect(mocks.list).toHaveBeenCalledTimes(2);
    expect(mocks.reorder).toHaveBeenCalledOnce();
    expect(mocks.error).toHaveBeenCalledOnce();
    expect(mocks.warn).not.toHaveBeenCalled();
  });
});

describe('natural testcase names', () => {
  it('matches Rust byte comparison, ASCII chunks, arbitrary digit runs and leading zeros', () => {
    const expected = [
      '',
      '-1',
      '0',
      '00',
      '1',
      '1a2',
      '1a10',
      '01',
      '2',
      '10',
      '999999999999999999999999999999999999999',
      '1000000000000000000000000000000000000000',
      'A',
      'a',
      'case2',
      'case10',
      'case_2',
      'case_10',
      'data01',
      'data2',
      '²',
      '１',
      '𐀀',
    ];
    expect([...expected].reverse().sort(naturalCompare)).toEqual(expected);
    for (const name of expected) expect(naturalCompare(name, name)).toBe(0);
  });

  it('assigns natural order before multi-file uploads regardless of input order', async () => {
    mocks.list.mockResolvedValue(cases(1, [10, 1]));
    const { manager } = await mount();
    const files = ['10.out', '01.in', '2.in', '10.in', '1.out', '2.out', '01.out', '1.in'].map(
      (name) => new File(['case'], name),
    );

    await manager.upload(files, 'normal');

    expect(mocks.create.mock.calls.map(([, body]) => [body.input_file, body.sort_order])).toEqual([
      ['1.in', 2],
      ['01.in', 3],
      ['2.in', 4],
      ['10.in', 5],
    ]);
  });
});
