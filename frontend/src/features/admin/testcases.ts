import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, shallowRef, watch, type Ref } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import {
  createTestcase,
  deleteTestcase,
  downloadTestcase,
  exportTestcases,
  getTestcase,
  listTestcases,
  reorderTestcases,
  replaceTestcaseFiles,
  updateTestcase,
  uploadTestcaseZip,
  type Testcase,
  type TestcaseUpdate,
} from './problemApi';
import { useAdminAction, useAdminError, useAdminQuery } from './requests';

const inlineLimit = 1024 * 1024;
const encoder = new TextEncoder();

function compareBytes(left: string, right: string) {
  const a = encoder.encode(left);
  const b = encoder.encode(right);
  for (let index = 0; index < Math.min(a.length, b.length); index += 1) {
    const order = a[index]! - b[index]!;
    if (order) return order;
  }
  return a.length - b.length;
}

export function naturalCompare(left: string, right: string) {
  const a = left.match(/[0-9]+|[^0-9]+/g) ?? [];
  const b = right.match(/[0-9]+|[^0-9]+/g) ?? [];
  for (let index = 0; index < Math.min(a.length, b.length); index += 1) {
    const first = a[index]!;
    const second = b[index]!;
    if (/^[0-9]/.test(first) && /^[0-9]/.test(second)) {
      const digits = first.replace(/^0+/, '');
      const other = second.replace(/^0+/, '');
      const order =
        digits.length - other.length || compareBytes(digits, other) || first.length - second.length;
      if (order) return order;
    } else {
      const order = compareBytes(first, second);
      if (order) return order;
    }
  }
  return a.length - b.length || compareBytes(left, right);
}

function compareTestcaseNames(left: Testcase, right: Testcase) {
  return naturalCompare(
    left.input_file.replace(/\.in$/, ''),
    right.input_file.replace(/\.in$/, ''),
  );
}

function testcasePairs(files: File[]) {
  const pairs = new Map<string, { in?: File; out?: File }>();
  for (const file of files) {
    const match = /^([A-Za-z0-9_-]+)\.(in|out)$/.exec(file.name);
    if (!match?.[1] || (match[2] !== 'in' && match[2] !== 'out') || file.size > inlineLimit) {
      throw new Error('请选择成对且不超过 1 MiB 的 .in 与 .out 文件。较大的文件请使用 ZIP。');
    }
    const stem = match[1];
    const side = match[2];
    const pair = pairs.get(stem) ?? {};
    if (pair[side]) throw new Error(`测试点 ${stem} 存在重复文件。`);
    pair[side] = file;
    pairs.set(stem, pair);
  }
  return [...pairs]
    .sort(([left], [right]) => naturalCompare(left, right))
    .map(([stem, pair]) => {
      if (!pair.in || !pair.out) throw new Error(`测试点 ${stem} 缺少配对文件。`);
      return { input: pair.in, output: pair.out };
    });
}

function definiteFailure(reason: unknown) {
  return (
    reason instanceof ApiError &&
    reason.status >= 400 &&
    reason.status < 500 &&
    reason.status !== 401 &&
    reason.status !== 408
  );
}

function downloadBlob(data: Blob, filename: string) {
  const url = URL.createObjectURL(data);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function useTestcases(id: Ref<number | undefined>) {
  const client = useApiClient();
  const notify = useNotify();
  const selected = ref<Testcase[]>([]);
  const request = useAdminQuery(async () => {
    if (!id.value) throw new ApiError(404, 'PROBLEM_NOT_FOUND');
    return listTestcases(id.value, client);
  });
  const target = shallowRef<Testcase>();
  const preview = useAdminQuery(async () => {
    if (!id.value || !target.value) throw new ApiError(404, 'PROBLEM_TESTCASE_MISSING');
    return getTestcase(id.value, target.value.id, client);
  });
  const action = useAdminAction();
  const download = useAdminAction();
  const uploadProgress = ref(0);
  const completedFiles = shallowRef<File[]>([]);
  const uploadNeedsRefresh = ref(false);
  const reorderNeedsRefresh = ref(false);
  const reordering = ref(false);
  let problemVisit = 0;
  const handleError = useAdminError();
  const rows = computed(() => request.data.value ?? []);
  const busy = computed(() => action.busy.value || reordering.value);
  const orderReady = computed(
    () =>
      request.data.value !== undefined &&
      !request.error.value &&
      !request.loading.value &&
      !busy.value &&
      !reorderNeedsRefresh.value,
  );
  const canReorder = computed(() => orderReady.value && rows.value.length > 1);

  function retainSelection() {
    const retained = new Set(selected.value.map((item) => item.id));
    selected.value = rows.value.filter((row) => retained.has(row.id));
  }

  async function refresh() {
    if (!id.value || reordering.value) return false;
    const visit = problemVisit;
    if (!(await request.loadLatest()) || visit !== problemVisit || reordering.value) return false;
    retainSelection();
    reorderNeedsRefresh.value = false;
    return true;
  }

  async function reorder(caseIds: number[]) {
    const problemId = id.value;
    if (!problemId || !canReorder.value) return false;
    const current = rows.value.map((row) => row.id);
    const permutation = new Set(caseIds);
    if (
      caseIds.length !== current.length ||
      permutation.size !== current.length ||
      !current.every((caseId) => permutation.has(caseId)) ||
      current.every((caseId, index) => caseId === caseIds[index])
    )
      return;

    const visit = problemVisit;
    reordering.value = true;
    request.reset(rows.value);
    try {
      const ordered = await reorderTestcases(problemId, { case_ids: caseIds }, client);
      if (visit !== problemVisit) return;
      request.reset(ordered);
      retainSelection();
      notify.success('测试点顺序已更新。');
    } catch (reason) {
      if (visit !== problemVisit || isAuthHandled(reason)) return;
      reorderNeedsRefresh.value = true;
      if (definiteFailure(reason)) notify.error(handleError(reason));
      else {
        if (reason instanceof ApiError && reason.status === 401) handleError(reason);
        if (visit !== problemVisit) return;
        notify.warn('排序结果未确认，正在刷新以核对当前顺序。');
      }
    } finally {
      if (visit === problemVisit) reordering.value = false;
    }
    if (visit === problemVisit && reorderNeedsRefresh.value) await refresh();
  }
  function moveCase(index: number, offset: -1 | 1) {
    if (!canReorder.value) return;
    const ordered = rows.value.map((row) => row.id);
    const next = index + offset;
    const current = ordered[index];
    const adjacent = ordered[next];
    if (current === undefined || adjacent === undefined) return;
    ordered[index] = adjacent;
    ordered[next] = current;
    return reorder(ordered);
  }

  function sortNaturally() {
    if (!canReorder.value) return;
    return reorder([...rows.value].sort(compareTestcaseNames).map((row) => row.id));
  }

  async function edit(row: Testcase) {
    target.value = row;
    preview.clear();
    await preview.load();
  }

  async function saveUpdate(update: TestcaseUpdate) {
    const problemId = id.value;
    const row = target.value;
    if (!row || !problemId || reordering.value) return false;
    const visit = problemVisit;
    const data = preview.data.value;
    if (!data || data.id !== row.id) return false;
    const sortOrder = update.sort_order !== row.sort_order ? update.sort_order : undefined;
    if (sortOrder !== undefined && !orderReady.value) return false;
    const body: TestcaseUpdate = {
      sort_order: sortOrder,
      is_enabled: update.is_enabled !== row.is_enabled ? update.is_enabled : undefined,
      input_content:
        !data.input_truncated && update.input_content !== data.input_content
          ? update.input_content
          : undefined,
      output_content:
        !data.output_truncated && update.output_content !== data.output_content
          ? update.output_content
          : undefined,
    };
    if (Object.values(body).every((value) => value === undefined)) return true;
    const saved = await action.run(() => updateTestcase(problemId, row.id, body, client));
    if (visit !== problemVisit) return false;
    if (saved) {
      notify.success('测试点已保存。');
      await refresh();
    }
    return saved && visit === problemVisit;
  }

  async function saveNew(input: string, output: string, sort: number, enabled: boolean) {
    const problemId = id.value;
    if (!problemId || !orderReady.value) return false;
    const visit = problemVisit;
    const saved = await action.run(() =>
      createTestcase(
        problemId,
        {
          input_content: input,
          output_content: output,
          sort_order: sort,
          is_enabled: enabled,
        },
        client,
      ),
    );
    if (visit !== problemVisit) return false;
    if (saved) {
      notify.success('测试点已保存。');
      await refresh();
    }
    return saved && visit === problemVisit;
  }

  async function replace(row: Testcase, input: File | null, output: File | null) {
    const problemId = id.value;
    if (!problemId || reordering.value || (!input && !output)) return false;
    const visit = problemVisit;
    const saved = await action.run(() =>
      replaceTestcaseFiles(problemId, row.id, input, output, client),
    );
    if (visit !== problemVisit) return false;
    if (saved) {
      notify.success('测试点已保存。');
      await refresh();
    }
    return saved && visit === problemVisit;
  }

  async function remove(cases: Testcase[]) {
    const problemId = id.value;
    if (!problemId || !cases.length || action.busy.value || reordering.value || request.error.value)
      return;
    const visit = problemVisit;
    const confirmed = new Set<number>();
    const failed: number[] = [];
    let uncertain = false;
    const completed = await action.run(async () => {
      for (const testcase of cases) {
        if (visit !== problemVisit) break;
        try {
          await deleteTestcase(problemId, testcase.id, client);
          confirmed.add(testcase.id);
        } catch (reason) {
          if (visit !== problemVisit) return;
          if (isAuthHandled(reason)) throw reason;
          failed.push(testcase.id);
          if (!definiteFailure(reason)) {
            handleError(reason);
            uncertain = true;
            break;
          }
        }
      }
    });
    if (visit !== problemVisit || !completed) return;
    selected.value = cases.filter((row) => !confirmed.has(row.id));
    await refresh();
    if (visit !== problemVisit) return;
    const pending = cases.length - confirmed.size - failed.length;
    const detail = uncertain ? '，存在未确认结果，请先查看刷新后的列表' : '';
    const summary = `已删除 ${confirmed.size} 项，失败或未确认 ${failed.length} 项，未执行 ${pending} 项${detail}。`;
    if (failed.length) notify.warn(summary);
    else notify.success(summary);
  }
  async function readFile(row: Testcase, side: 'in' | 'out') {
    const problemId = id.value;
    if (!problemId) return;
    await download.run(async () => {
      const blob = await downloadTestcase(problemId, row.id, side, client);
      downloadBlob(
        blob,
        (side === 'in' ? row.input_file : row.output_file).split(/[\\/]/).pop() ??
          `case-${row.id}.${side}`,
      );
    });
  }

  async function exportZip() {
    const problemId = id.value;
    if (!problemId) return;
    await download.run(async () => {
      const blob = await exportTestcases(problemId, client);
      downloadBlob(blob, `problem-${problemId}-testcases.zip`);
    });
  }

  async function upload(files: File[], mode: 'normal' | 'append' | 'replace') {
    const problemId = id.value;
    if (
      !problemId ||
      !files.length ||
      busy.value ||
      uploadNeedsRefresh.value ||
      (mode === 'normal' && !orderReady.value)
    )
      return false;
    const visit = problemVisit;
    uploadProgress.value = 0;
    if (mode !== 'normal') {
      const [file] = files;
      if (!file || files.length !== 1) {
        notify.error('请选择一个 ZIP 文件。');
        return;
      }
      let uncertain = false;
      const saved = await action.run(async () => {
        try {
          await uploadTestcaseZip(problemId, mode, file, client);
        } catch (reason) {
          if (visit !== problemVisit) return;
          if (isAuthHandled(reason)) throw reason;
          uncertain = !definiteFailure(reason);
          if (!uncertain) throw reason;
          handleError(reason);
          notify.error('上传结果未确认。请刷新并核对列表后重新选择文件。');
        }
      });
      if (visit !== problemVisit) return;
      if (saved && !uncertain) {
        completedFiles.value = [...completedFiles.value, file];
        notify.success('测试点已上传。');
      }
      if (saved || uncertain) await refresh();
      if (visit === problemVisit) uploadNeedsRefresh.value = uncertain;
      return;
    }
    let pairs: ReturnType<typeof testcasePairs>;
    try {
      pairs = testcasePairs(files);
    } catch (reason) {
      notify.error(reason instanceof Error ? reason.message : '测试点文件校验失败。');
      return;
    }
    const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
    let sort = nextSortOrder();
    const failed: string[] = [];
    let done = 0;
    const completed = await action.run(async () => {
      for (const { input, output } of pairs) {
        if (visit !== problemVisit) break;
        let inputText: string;
        let outputText: string;
        try {
          inputText = decoder.decode(await input.arrayBuffer());
          outputText = decoder.decode(await output.arrayBuffer());
        } catch {
          failed.push(`${input.name}（请使用 ZIP 上传非 UTF-8 文件）`);
          done += 1;
          continue;
        }
        if (visit !== problemVisit) break;
        try {
          await createTestcase(
            problemId,
            {
              input_content: inputText,
              output_content: outputText,
              input_file: input.name,
              output_file: output.name,
              sort_order: sort,
              is_enabled: true,
            },
            client,
          );
          sort += 1;
          if (visit === problemVisit)
            completedFiles.value = [...completedFiles.value, input, output];
        } catch (reason) {
          if (visit !== problemVisit) return;
          if (isAuthHandled(reason)) throw reason;
          failed.push(input.name);
          if (!definiteFailure(reason)) {
            uploadNeedsRefresh.value = true;
            handleError(reason);
            break;
          }
        }
        done += 1;
        if (visit === problemVisit) uploadProgress.value = Math.round((100 * done) / pairs.length);
      }
    });
    if (visit !== problemVisit || !completed) return;
    if (failed.length) {
      notify.error(
        `失败或未确认：${failed.join('、')}。`,
        uploadNeedsRefresh.value ? '请刷新并核对列表后重新选择文件。' : undefined,
      );
    } else {
      notify.success('测试点已上传。');
    }
    await refresh();
  }

  function nextSortOrder() {
    return rows.value.reduce((largest, row) => Math.max(largest, row.sort_order), -1) + 1;
  }

  watch(
    id,
    () => {
      problemVisit += 1;
      target.value = undefined;
      selected.value = [];
      preview.clear();
      request.clear();
      action.clear();
      download.clear();
      completedFiles.value = [];
      uploadNeedsRefresh.value = false;
      reorderNeedsRefresh.value = false;
      reordering.value = false;
      uploadProgress.value = 0;
      void refresh();
    },
    { immediate: true, flush: 'sync' },
  );
  onScopeDispose(() => {
    problemVisit += 1;
  });

  return {
    rows,
    request,
    preview,
    action,
    busy,
    download,
    selected,
    uploadProgress,
    completedFiles,
    uploadNeedsRefresh,
    reorderNeedsRefresh,
    reordering,
    orderReady,
    canReorder,
    reorder,
    moveCase,
    sortNaturally,
    edit,
    refresh,
    saveNew,
    saveUpdate,
    replace,
    remove,
    readFile,
    exportZip,
    upload,
    nextSortOrder,
  };
}
